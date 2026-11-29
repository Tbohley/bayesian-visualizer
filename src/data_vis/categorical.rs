//! Exact incremental categorical counts. Raw draws remain shared for linked selection.
use super::*;
use std::sync::Arc;

/// Whole categories keep a predicate over shared draws and exact per-row totals.
/// Selecting one never materializes a set containing every matching draw ID.
#[derive(Clone, Debug)]
pub struct CategoryData {
    pub classes: usize,
    pub counts: Vec<u64>,
    pub draws: Vec<Arc<[f64]>>,
    pub extents: Vec<usize>,
}
pub(super) fn catch_up_categories(
    selections: &mut SampleSelections,
    results: Option<&InferenceResultResource>,
) {
    let Some(results) = results else {
        return;
    };
    for entry in &mut selections.entries {
        if let SelectionSource::Category { node_id, data, .. } = &mut entry.source {
            if let Some(draws) = results.0.samples_by_node.get(node_id) {
                for draw in draws.iter().skip(data.draws.len()) {
                    for (row, &class) in draw.iter().enumerate() {
                        data.counts[row * data.classes + class as usize] += 1;
                    }
                }
                data.draws
                    .extend(draws.iter().skip(data.draws.len()).cloned());
            }
        }
    }
}
#[derive(Component)]
pub(super) struct CategoryPlotCounts(pub Vec<u64>);

#[derive(Default)]
pub(crate) struct CategoricalCache {
    nodes: HashMap<u32, Counts>,
}
struct Counts {
    anchor: Arc<[f64]>,
    classes: usize,
    processed: usize,
    counts: Vec<u64>,
    highlighted: Vec<f64>,
    highlighted_processed: usize,
    revision: (u32, u32),
}

impl CategoricalCache {
    pub(super) fn counts(&self, id: u32) -> &[u64] {
        &self.nodes[&id].counts
    }
    pub fn histogram(
        &mut self,
        id: u32,
        classes: usize,
        results: &crate::bayesian_core::InferenceResult,
        plate_ids: &[u32],
        selections: Option<&SampleSelections>,
        plates: Option<&PlateIndexSelections>,
        revision: (u32, u32),
    ) -> Result<(Histogram, Option<Histogram>, Vec<Vec<usize>>), String> {
        let draws = results
            .samples_by_node
            .get(&id)
            .ok_or("No categorical samples")?;
        let first = draws.first().ok_or("No categorical samples")?;
        let rows = first.len();
        let extents = &results.node_extents[&id];
        if classes == 0 || rows != extents.iter().product::<usize>() {
            return Err("Invalid categorical dimensions".into());
        }
        let reset = self.nodes.get(&id).is_none_or(|c| {
            !Arc::ptr_eq(&c.anchor, first) || c.classes != classes || c.processed > draws.len()
        });
        if reset {
            self.nodes.insert(
                id,
                Counts {
                    anchor: first.clone(),
                    classes,
                    processed: 0,
                    counts: vec![0; rows * classes],
                    highlighted: vec![0.; rows * classes],
                    highlighted_processed: 0,
                    revision,
                },
            );
        }
        let cache = self.nodes.get_mut(&id).unwrap();
        for draw in &draws[cache.processed..] {
            if draw.len() != rows {
                return Err("Categorical row count changed".into());
            }
            for (row, &value) in draw.iter().enumerate() {
                if !value.is_finite()
                    || value < 0.
                    || value.fract() != 0.
                    || value >= classes as f64
                {
                    return Err("Invalid categorical value".into());
                }
                cache.counts[row * classes + value as usize] += 1;
            }
        }
        cache.processed = draws.len();
        let paths = (0..rows)
            .map(|mut row| {
                let mut path = vec![0; extents.len()];
                for (axis, &extent) in extents.iter().enumerate().rev() {
                    path[axis] = row % extent;
                    row /= extent;
                }
                path
            })
            .collect::<Vec<_>>();
        let selected = selections.is_some_and(|s| !s.entries.is_empty())
            || plates.is_some_and(|s| !s.ranges_by_plate.is_empty());
        if revision != cache.revision {
            cache.highlighted.fill(0.);
            cache.highlighted_processed = 0;
            cache.revision = revision;
        }
        if selected {
            let matchers = paths
                .iter()
                .map(|path| row_selection(selections, plates, plate_ids, path))
                .collect::<Vec<_>>();
            // A plate-only selection can use counters directly, even on first open.
            let own_classes = selections.filter(|s| !s.entries.is_empty() && s.entries.iter().all(|e| matches!(&e.source, SelectionSource::Category { node_id, .. } if *node_id == id)));
            if let Some(selected) = own_classes {
                for row in 0..rows {
                    for class in 0..classes {
                        let included = plate_instance_is_selected(plate_ids, &paths[row], plates) || selected.entries.iter().any(|e| matches!(&e.source, SelectionSource::Category { class: c, .. } if *c == class));
                        cache.highlighted[row * classes + class] = if included {
                            cache.counts[row * classes + class] as f64
                        } else {
                            0.
                        };
                    }
                }
            } else if selections.is_none_or(|s| s.entries.is_empty()) {
                for (row, matcher) in matchers.iter().enumerate() {
                    for class in 0..classes {
                        cache.highlighted[row * classes + class] =
                            cache.counts[row * classes + class] as f64 * matcher.weight(0);
                    }
                }
            } else if selections.is_some_and(|s| {
                s.entries.iter().any(|e| {
                    !e.draws_by_instance.is_empty()
                        || matches!(e.source, SelectionSource::Category { .. })
                })
            }) {
                for (draw_index, draw) in draws.iter().enumerate().skip(cache.highlighted_processed)
                {
                    for (row, &value) in draw.iter().enumerate() {
                        cache.highlighted[row * classes + value as usize] +=
                            matchers[row].weight(draw_index);
                    }
                }
            }
            cache.highlighted_processed = draws.len();
        }
        let histogram = |counts: Vec<f64>| {
            let max_count = counts.iter().copied().fold(0., f64::max);
            Histogram {
                kind: HistogramKind::Categorical,
                domain: HistogramDomain {
                    min: -0.5,
                    max: classes as f64 - 0.5,
                },
                bins: counts
                    .into_iter()
                    .enumerate()
                    .map(|(class, count)| HistogramBin {
                        lower: class as f64 - 0.5,
                        upper: class as f64 + 0.5,
                        count,
                    })
                    .collect(),
                max_count,
            }
        };
        let total = (0..classes)
            .map(|class| {
                (0..rows)
                    .map(|row| cache.counts[row * classes + class] as f64)
                    .sum()
            })
            .collect();
        let highlight = selected.then(|| {
            histogram(
                (0..classes)
                    .map(|class| {
                        (0..rows)
                            .map(|row| cache.highlighted[row * classes + class])
                            .sum()
                    })
                    .collect(),
            )
        });
        Ok((histogram(total), highlight, paths))
    }
}

pub(super) fn category_count(graph: &GraphIRResource, id: u32) -> Option<usize> {
    use crate::bayesian_core::{NodeIR, ValueType};
    let NodeIR::Random { dist_type, params } = graph.0.graph().nodes.get(&id)? else {
        return None;
    };
    if dist_type != "Categorical" {
        return None;
    }
    match graph.0.node_shapes()[&params[0].from_node].value_type {
        ValueType::Vector { length, .. } => Some(length),
        _ => None,
    }
}

struct SelectionJob {
    node_id: u32,
    bounds: (f64, f64),
    anchor: Arc<[f64]>,
    selection: SampleSelection,
    processed: usize,
    task: bevy::tasks::Task<HashMap<Vec<usize>, HashSet<usize>>>,
}
#[derive(Resource, Default)]
pub(crate) struct CategorySelectionJobs(Vec<SelectionJob>);
impl CategorySelectionJobs {
    pub(super) fn is_pending(&self) -> bool {
        !self.0.is_empty()
    }
}

pub(super) fn select_category(
    commands: &mut Commands,
    plot: &HistogramPlot,
    index: usize,
    selections: &mut SampleSelections,
    results: Option<&InferenceResultResource>,
    cached: Option<&CategoryPlotCounts>,
) {
    let HistogramSubject::Node(node_id) = plot.subject else {
        return;
    };
    let bounds = (plot.bins[index].lower, plot.bins[index].upper);
    let removing = selections
        .entries
        .iter()
        .any(|e| e.source.histogram_range_for(node_id) == Some(bounds));
    if removing || !plot.samples.is_empty() {
        toggle_category_bin(plot, index, selections);
        return;
    }
    if let (Some(cached), Some(results)) = (cached, results) {
        if let Some(draws) = results.0.samples_by_node.get(&node_id) {
            let mut counts = cached.0.clone();
            let processed = counts.iter().sum::<u64>() as usize / plot.instance_paths.len().max(1);
            for draw in draws.iter().skip(processed) {
                for (row, &class) in draw.iter().enumerate() {
                    counts[row * plot.bins.len() + class as usize] += 1;
                }
            }
            selections.entries.push(SampleSelection {
                source: SelectionSource::Category {
                    node_id,
                    class: index,
                    data: CategoryData {
                        classes: plot.bins.len(),
                        counts,
                        draws: draws.clone(),
                        extents: results.0.node_extents[&node_id].clone(),
                    },
                },
                context_plate_ids: plot.plate_ids.clone(),
                context_instance_paths: plot.instance_paths.clone(),
                draws_by_instance: HashMap::new(),
            });
            return;
        }
    }
    let Some(draws) = results.and_then(|r| r.0.samples_by_node.get(&node_id)) else {
        return;
    };
    if draws.len().saturating_mul(plot.instance_paths.len()) <= 100_000 {
        toggle_category_bin(plot, index, selections);
        let values = collect_selection(draws, &plot.instance_paths, bounds);
        if let Some(entry) = selections
            .entries
            .iter_mut()
            .find(|e| e.source.histogram_range_for(node_id) == Some(bounds))
        {
            entry.draws_by_instance = values;
        }
        return;
    }
    let Some(anchor) = draws.first().cloned() else {
        return;
    };
    let processed = draws.len();
    let selection = SampleSelection {
        source: SelectionSource::Histogram {
            node_id,
            lower: bounds.0,
            upper: bounds.1,
        },
        context_plate_ids: plot.plate_ids.clone(),
        context_instance_paths: plot.instance_paths.clone(),
        draws_by_instance: HashMap::new(),
    };
    let draws = draws.clone(); // Arc handles only; posterior arrays are never copied.
    let paths = plot.instance_paths.clone();
    let task = bevy::tasks::AsyncComputeTaskPool::get().spawn(async move {
        let mut selected = vec![HashSet::new(); paths.len()];
        for (draw_index, draw) in draws.iter().enumerate() {
            for (row, &value) in draw.iter().enumerate() {
                if value >= bounds.0 && value <= bounds.1 {
                    selected[row].insert(draw_index);
                }
            }
            if draw_index % 1024 == 0 {
                bevy::tasks::futures_lite::future::yield_now().await;
            }
        }
        paths
            .into_iter()
            .zip(selected)
            .filter(|(_, draws)| !draws.is_empty())
            .collect()
    });
    commands.queue(move |world: &mut World| {
        if !world.contains_resource::<CategorySelectionJobs>() {
            world.insert_resource(CategorySelectionJobs::default());
        }
        let mut jobs = world.resource_mut::<CategorySelectionJobs>();
        // A second click cancels the request while the old committed selection
        // remains intact. Pending work never masquerades as zero selected draws.
        if let Some(index) = jobs
            .0
            .iter()
            .position(|j| j.node_id == node_id && j.bounds == bounds)
        {
            jobs.0.remove(index);
            return;
        }
        jobs.0.push(SelectionJob {
            node_id,
            bounds,
            anchor,
            selection,
            processed,
            task,
        });
    });
}

fn collect_selection(
    draws: &[Arc<[f64]>],
    paths: &[Vec<usize>],
    bounds: (f64, f64),
) -> HashMap<Vec<usize>, HashSet<usize>> {
    paths
        .iter()
        .enumerate()
        .filter_map(|(row, path)| {
            let selected = draws
                .iter()
                .enumerate()
                .filter_map(|(index, draw)| {
                    (draw[row] >= bounds.0 && draw[row] <= bounds.1).then_some(index)
                })
                .collect::<HashSet<_>>();
            (!selected.is_empty()).then(|| (path.clone(), selected))
        })
        .collect()
}

pub fn poll_category_selections(
    jobs: Option<ResMut<CategorySelectionJobs>>,
    selections: Option<ResMut<SampleSelections>>,
    results: Option<Res<InferenceResultResource>>,
    view: Option<Single<&HistogramView>>,
    joint: Option<Single<&JointDistributionView>>,
    mut commands: Commands,
) {
    let Some(mut jobs) = jobs else {
        return;
    };
    let Some(mut selections) = selections else {
        jobs.0.clear();
        return;
    };
    let mut updated = false;
    jobs.0.retain_mut(|job| {
        if !results
            .as_ref()
            .and_then(|r| r.0.samples_by_node.get(&job.node_id))
            .and_then(|d| d.first())
            .is_some_and(|first| Arc::ptr_eq(first, &job.anchor))
        {
            return false;
        }
        if let Some(selected) = bevy::tasks::futures::check_ready(&mut job.task) {
            let mut selection = job.selection.clone();
            selection.draws_by_instance = selected;
            // Include draws received while the background snapshot was matching.
            if let Some(draws) = results
                .as_ref()
                .and_then(|r| r.0.samples_by_node.get(&job.node_id))
            {
                for (index, draw) in draws.iter().enumerate().skip(job.processed) {
                    for (row, path) in selection.context_instance_paths.iter().enumerate() {
                        if draw[row] >= job.bounds.0 && draw[row] <= job.bounds.1 {
                            selection
                                .draws_by_instance
                                .entry(path.clone())
                                .or_default()
                                .insert(index);
                        }
                    }
                }
            }
            selections.entries.push(selection);
            updated = true;
            false
        } else {
            true
        }
    });
    if updated {
        if let Some(view) = view {
            reopen_histogram(&mut commands, &view);
        }
        reopen_joint_if_open(&mut commands, joint.map(|j| *j));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bayesian_core::{GraphIR, InferenceResult, NodeIR, ParamIR, PlateIR, Value};

    fn fixture(draw_count: usize, rows: usize) -> (GraphIRResource, InferenceResult) {
        let mut graph = GraphIR::new();
        graph.nodes.insert(
            1,
            NodeIR::Constant {
                value: Value::RealVector(vec![0.5, 0.5].into()),
            },
        );
        graph.nodes.insert(
            2,
            NodeIR::Random {
                dist_type: "Categorical".into(),
                params: vec![ParamIR { from_node: 1 }],
            },
        );
        graph.plates.insert(
            9,
            PlateIR {
                id: 9,
                n: rows,
                nodes: vec![2],
                plates: vec![],
                data: HashMap::new(),
                mapping: HashMap::new(),
            },
        );
        let compiled = graph.compile().unwrap();
        let pattern: Arc<[f64]> = (0..rows)
            .map(|row| (row % 2) as f64)
            .collect::<Vec<_>>()
            .into();
        let results = InferenceResult {
            seed: 1,
            n_samples: draw_count,
            n_warmup: 0,
            samples_by_node: HashMap::from([(2, vec![pattern; draw_count])]),
            node_extents: compiled.posterior_node_extents(),
            node_shapes: compiled.node_shapes().clone(),
            traces: vec![],
        };
        (GraphIRResource(compiled), results)
    }

    #[test]
    fn categorical_counts_are_incremental_exact_and_filter_by_plate() {
        let (_, mut results) = fixture(10, 4);
        let mut cache = CategoricalCache::default();
        let (first, _, _) = cache
            .histogram(2, 2, &results, &[9], None, None, (0, 0))
            .unwrap();
        assert_eq!(
            first.bins.iter().map(|b| b.count).collect::<Vec<_>>(),
            vec![20., 20.]
        );
        let (same, _, _) = cache
            .histogram(2, 2, &results, &[9], None, None, (0, 0))
            .unwrap();
        assert_eq!(first, same);
        let next: Arc<[f64]> = vec![1., 1., 1., 1.].into();
        results.samples_by_node.get_mut(&2).unwrap().push(next);
        results.n_samples += 1;
        let mut plates = PlateIndexSelections::default();
        plates.union(9, 0, 0);
        let (all, selected, _) = cache
            .histogram(2, 2, &results, &[9], None, Some(&plates), (0, 1))
            .unwrap();
        assert_eq!(
            all.bins.iter().map(|b| b.count).collect::<Vec<_>>(),
            vec![20., 24.]
        );
        assert_eq!(
            selected
                .unwrap()
                .bins
                .iter()
                .map(|b| b.count)
                .collect::<Vec<_>>(),
            vec![10., 1.]
        );
        assert_eq!(cache.nodes[&2].counts.len(), 8);
        assert_eq!(cache.nodes[&2].processed, 11);
    }

    #[test]
    fn categorical_linked_highlights_match_reference_projection_and_reset_on_new_results() {
        let (_, results) = fixture(4, 4);
        let instances = results.samples_for_node(2).unwrap();
        let selections = SampleSelections {
            entries: vec![SampleSelection {
                source: SelectionSource::Histogram {
                    node_id: 2,
                    lower: -0.5,
                    upper: 0.5,
                },
                context_plate_ids: vec![9],
                context_instance_paths: vec![vec![0], vec![1], vec![2], vec![3]],
                draws_by_instance: HashMap::from([
                    (vec![0], HashSet::from([0, 1])),
                    (vec![2], HashSet::from([2])),
                ]),
            }],
        };
        let expected = linked_samples_for_selections(&instances, Some(&selections), None, &[9]);
        let reference = build_weighted_histogram(
            &expected,
            2,
            HistogramDomain {
                min: -0.5,
                max: 1.5,
            },
        )
        .unwrap();
        let mut cache = CategoricalCache::default();
        let (_, selected, _) = cache
            .histogram(2, 2, &results, &[9], Some(&selections), None, (1, 0))
            .unwrap();
        assert_eq!(selected.unwrap().bins, reference.bins);
        let (_, replacement) = fixture(2, 4);
        let (all, _, _) = cache
            .histogram(2, 2, &replacement, &[9], None, None, (0, 0))
            .unwrap();
        assert_eq!(all.bins.iter().map(|b| b.count).sum::<f64>(), 8.);
    }

    #[test]
    fn thirty_million_assignments_render_without_expanded_plot_samples() {
        let (graph, results) = fixture(150_000, 200);
        let mut app = App::new();
        app.init_resource::<HistogramBinCount>()
            .add_observer(open_histogram_panel);
        app.insert_resource(graph)
            .insert_resource(InferenceResultResource(results));
        let start = std::time::Instant::now();
        app.world_mut().trigger(OpenHistogramPanel {
            subject: HistogramSubject::Node(2),
            clear_toasts: false,
        });
        app.world_mut().flush();
        let first = start.elapsed();
        let plot = app
            .world_mut()
            .query::<&HistogramPlot>()
            .single(app.world())
            .unwrap();
        assert!(plot.samples.is_empty());
        assert_eq!(plot.instance_paths.len(), 200);
        assert_eq!(
            plot.bins.iter().map(|b| b.count).collect::<Vec<_>>(),
            vec![15_000_000., 15_000_000.]
        );
        let start = std::time::Instant::now();
        app.world_mut().trigger(OpenHistogramPanel {
            subject: HistogramSubject::Node(2),
            clear_toasts: false,
        });
        app.world_mut().flush();
        eprintln!(
            "30 million assignments: first open {first:?}, cached refresh {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn whole_category_selection_uses_row_counts_without_building_draw_sets() {
        use bevy::ecs::system::RunSystemOnce;
        let (graph, results) = fixture(150_000, 200);
        let mut app = App::new();
        app.init_resource::<HistogramBinCount>()
            .init_resource::<SampleSelections>()
            .add_observer(open_histogram_panel);
        app.insert_resource(graph)
            .insert_resource(InferenceResultResource(results));
        app.world_mut().trigger(OpenHistogramPanel {
            subject: HistogramSubject::Node(2),
            clear_toasts: false,
        });
        app.world_mut().flush();
        let start = std::time::Instant::now();
        app.world_mut()
            .run_system_once(
                |mut commands: Commands,
                 plots: Query<(&HistogramPlot, &CategoryPlotCounts)>,
                 results: Res<InferenceResultResource>,
                 mut selections: ResMut<SampleSelections>| {
                    let (plot, cached) = plots.single().unwrap();
                    select_category(
                        &mut commands,
                        plot,
                        1,
                        &mut selections,
                        Some(&results),
                        Some(cached),
                    );
                },
            )
            .unwrap();
        assert!(!app.world().contains_resource::<CategorySelectionJobs>());
        let selections = app.world().resource::<SampleSelections>();
        assert!(selections.entries[0].draws_by_instance.is_empty());
        assert_eq!(selections.point_count(), 15_000_000);
        let observed = (0..200)
            .map(|row| PosteriorSample {
                draw_index: row,
                value: row as f64,
            })
            .collect::<Vec<_>>();
        let mut cache = ObservedLinkCache::default();
        let linked = cache.samples(
            &observed,
            9,
            Some(selections),
            None,
            Some(&app.world().resource::<InferenceResultResource>().0),
            1,
        );
        assert_eq!(linked.len(), 100);
        assert!(
            linked
                .iter()
                .all(|s| s.weight == 1. && s.value as usize % 2 == 1)
        );
        eprintln!(
            "Cached category selection and observed shading for 30M assignments: {:?}",
            start.elapsed()
        );
        // Other variables can still query the exact saved draw identities lazily.
        assert_eq!(
            row_selection(Some(selections), None, &[9], &[1]).weight(149_999),
            1.
        );
        assert_eq!(
            row_selection(Some(selections), None, &[9], &[0]).weight(149_999),
            0.
        );
    }

    #[test]
    fn cached_memberships_use_most_likely_classes_and_preserve_arbitrary_selection_union() {
        let (_, mut results) = fixture(3, 2);
        results.samples_by_node.insert(
            2,
            vec![
                Arc::from(vec![0., 0.]),
                Arc::from(vec![0., 1.]),
                Arc::from(vec![1., 1.]),
            ],
        );
        let data = CategoryData {
            classes: 2,
            counts: vec![2, 1, 1, 2],
            draws: results.samples_by_node[&2].clone(),
            extents: vec![2],
        };
        let mut selected = SampleSelections {
            entries: vec![SampleSelection {
                source: SelectionSource::Category {
                    node_id: 2,
                    class: 0,
                    data: data.clone(),
                },
                context_plate_ids: vec![9],
                context_instance_paths: vec![vec![0], vec![1]],
                draws_by_instance: HashMap::new(),
            }],
        };
        let observations = [
            PosteriorSample {
                draw_index: 0,
                value: 10.,
            },
            PosteriorSample {
                draw_index: 1,
                value: 20.,
            },
        ];
        let mut cache = ObservedLinkCache::default();
        let linked = cache.samples(&observations, 9, Some(&selected), None, Some(&results), 1);
        assert_eq!(
            linked.iter().map(|s| s.weight).collect::<Vec<_>>(),
            vec![1.]
        );
        let mut other = selected.entries[0].clone();
        other.source = SelectionSource::Category {
            node_id: 2,
            class: 1,
            data,
        };
        selected.entries.push(other);
        let linked = cache.samples(&observations, 9, Some(&selected), None, Some(&results), 2);
        assert_eq!(
            linked.iter().map(|s| s.weight).collect::<Vec<_>>(),
            vec![1., 1.]
        );
        selected.entries.pop();
        selected.entries.push(SampleSelection {
            source: SelectionSource::Histogram {
                node_id: 99,
                lower: 0.,
                upper: 1.,
            },
            context_plate_ids: vec![9],
            context_instance_paths: vec![vec![0], vec![1]],
            draws_by_instance: HashMap::from([(vec![0], HashSet::from([2]))]),
        });
        let linked = cache.samples(&observations, 9, Some(&selected), None, Some(&results), 3);
        assert_eq!(
            linked.iter().map(|s| s.weight).collect::<Vec<_>>(),
            vec![1., 1. / 3.]
        );
    }

    #[test]
    fn large_category_selection_finishes_in_background_and_clear_discards_pending_work() {
        use bevy::ecs::system::RunSystemOnce;
        let (graph, results) = fixture(2_000, 200);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<HistogramBinCount>()
            .init_resource::<SampleSelections>()
            .add_observer(open_histogram_panel)
            .add_systems(Update, poll_category_selections);
        app.insert_resource(graph)
            .insert_resource(InferenceResultResource(results));
        app.world_mut().trigger(OpenHistogramPanel {
            subject: HistogramSubject::Node(2),
            clear_toasts: false,
        });
        app.world_mut().flush();
        let select = |mut commands: Commands,
                      plots: Query<&HistogramPlot>,
                      results: Res<InferenceResultResource>,
                      mut selections: ResMut<SampleSelections>| {
            select_category(
                &mut commands,
                plots.single().unwrap(),
                1,
                &mut selections,
                Some(&results),
                None,
            );
        };
        app.world_mut().run_system_once(select).unwrap();
        assert!(
            app.world()
                .resource::<SampleSelections>()
                .entries
                .is_empty()
        );
        assert!(app.world().resource::<CategorySelectionJobs>().is_pending());
        let status = app
            .world_mut()
            .spawn((Text::new(""), HistogramSelectionStatus))
            .id();
        app.world_mut()
            .spawn((Node::default(), HistogramSelectionControls));
        app.world_mut()
            .run_system_once(update_histogram_selection_controls)
            .unwrap();
        assert_eq!(
            app.world().get::<Text>(status).unwrap().0,
            "Updating selection..."
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !app.world().resource::<CategorySelectionJobs>().0.is_empty() {
            app.update();
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        assert_eq!(
            app.world().resource::<SampleSelections>().point_count(),
            200_000
        );
        let plot = app
            .world_mut()
            .query::<&HistogramPlot>()
            .single(app.world())
            .unwrap();
        assert_eq!(plot.highlighted_bins.as_ref().unwrap()[1].count, 200_000.);
        assert!(plot.samples.is_empty());
        app.world_mut().run_system_once(select).unwrap(); // toggle off
        app.world_mut().run_system_once(select).unwrap(); // request it again
        app.world_mut().run_system_once(select).unwrap(); // cancel pending request
        assert!(!app.world().resource::<CategorySelectionJobs>().is_pending());
        assert!(
            app.world()
                .resource::<SampleSelections>()
                .entries
                .is_empty()
        );
        app.world_mut().run_system_once(select).unwrap(); // request again
        app.world_mut().remove_resource::<SampleSelections>();
        app.update();
        assert!(app.world().resource::<CategorySelectionJobs>().0.is_empty());
        assert!(!app.world().contains_resource::<SampleSelections>());
    }
}
