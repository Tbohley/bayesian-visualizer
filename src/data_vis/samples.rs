//! Sample populations and projection of selections across plate contexts.
use super::*;

pub(super) fn pool_instance_samples(instances: &[NodeInstanceSamples]) -> Vec<PosteriorSample> {
    instances
        .iter()
        .flat_map(|instance| instance.samples.iter().copied())
        .collect()
}

pub(super) fn histogram_samples(
    instances: &[NodeInstanceSamples],
) -> (Vec<HistogramSample>, Vec<Vec<usize>>) {
    let paths = instances
        .iter()
        .map(|instance| instance.indices.clone())
        .collect();
    let samples = instances
        .iter()
        .enumerate()
        .flat_map(|(instance, values)| {
            values.samples.iter().map(move |sample| HistogramSample {
                instance,
                draw_index: sample.draw_index,
                value: sample.value,
            })
        })
        .collect();
    (samples, paths)
}

pub(super) fn displayed_instance_samples(
    instances: &[NodeInstanceSamples],
) -> (NodeInstanceSamples, HistogramPopulation) {
    if instances.len() == 1 {
        (
            instances[0].clone(),
            HistogramPopulation::Instance(instances[0].indices.clone()),
        )
    } else {
        // A posterior draw contributes one point for every concrete plate
        // instance. Repeated draw indices are therefore intentional here.
        (
            NodeInstanceSamples {
                indices: Vec::new(),
                samples: pool_instance_samples(instances),
            },
            HistogramPopulation::Pooled {
                instance_count: instances.len(),
            },
        )
    }
}

pub(super) fn format_selection_ranges(ranges: &[(usize, usize)]) -> String {
    const DISPLAY_LIMIT: usize = 6;
    let mut display = ranges
        .iter()
        .take(DISPLAY_LIMIT)
        .map(|&(start, end)| {
            if start == end {
                start.to_string()
            } else {
                format!("{start}-{end}")
            }
        })
        .collect::<Vec<_>>();
    if ranges.len() > DISPLAY_LIMIT {
        display.push(format!("... (+{} ranges)", ranges.len() - DISPLAY_LIMIT));
    }
    if display.is_empty() {
        "none".to_string()
    } else {
        display.join(", ")
    }
}

#[cfg(test)]
pub(super) fn linked_samples(
    instances: &[NodeInstanceSamples],
    selection: &SampleSelection,
    target_plate_ids: &[u32],
) -> Vec<WeightedSample> {
    let weights = selection_weights(
        instances,
        &selection.context_plate_ids,
        &selection.context_instance_paths,
        &selection.draws_by_instance,
        target_plate_ids,
    );
    instances
        .iter()
        .flat_map(|instance| {
            instance.samples.iter().filter_map(|sample| {
                Some(WeightedSample {
                    value: sample.value,
                    weight: *weights.get(&(instance.indices.clone(), sample.draw_index))?,
                })
            })
        })
        .collect()
}

#[cfg(test)]
fn selection_weights(
    instances: &[NodeInstanceSamples],
    context_plate_ids: &[u32],
    context_instance_paths: &[Vec<usize>],
    draws_by_instance: &HashMap<Vec<usize>, HashSet<usize>>,
    target_plate_ids: &[u32],
) -> HashMap<(Vec<usize>, usize), f64> {
    let shared = shared_plate_positions(context_plate_ids, target_plate_ids);
    let mut instances_by_prefix = HashMap::<Vec<usize>, usize>::new();
    for indices in context_instance_paths {
        *instances_by_prefix
            .entry(project_context_path(indices, &shared, true))
            .or_default() += 1;
    }

    let mut weights_by_prefix = HashMap::<Vec<usize>, HashMap<usize, f64>>::new();
    for (indices, draws) in draws_by_instance {
        let prefix = project_context_path(indices, &shared, true);
        let weight = 1.0 / instances_by_prefix[&prefix] as f64;
        let weights = weights_by_prefix.entry(prefix).or_default();
        for draw in draws {
            *weights.entry(*draw).or_default() += weight;
        }
    }

    let mut result = HashMap::new();
    for instance in instances {
        let key = project_context_path(&instance.indices, &shared, false);
        let Some(weights) = weights_by_prefix.get(&key) else {
            continue;
        };
        for sample in &instance.samples {
            if let Some(weight) = weights.get(&sample.draw_index) {
                result.insert((instance.indices.clone(), sample.draw_index), *weight);
            }
        }
    }
    result
}

pub(super) fn plate_instance_is_selected(
    target_plate_ids: &[u32],
    target_path: &[usize],
    plate_selections: Option<&PlateIndexSelections>,
) -> bool {
    plate_selections.is_some_and(|selections| {
        target_plate_ids
            .iter()
            .enumerate()
            .any(|(position, &plate_id)| {
                target_path
                    .get(position)
                    .is_some_and(|&index| selections.contains(plate_id, index))
            })
    })
}

pub(super) fn linked_samples_for_selections(
    instances: &[NodeInstanceSamples],
    selections: Option<&SampleSelections>,
    plate_selections: Option<&PlateIndexSelections>,
    target_plate_ids: &[u32],
) -> Vec<WeightedSample> {
    if selections.is_none_or(|s| s.entries.is_empty())
        && plate_selections.is_none_or(|s| s.ranges_by_plate.is_empty())
    {
        return Vec::new();
    }
    instances
        .iter()
        .flat_map(|instance| {
            let matcher = row_selection(
                selections,
                plate_selections,
                target_plate_ids,
                &instance.indices,
            );
            instance.samples.iter().filter_map(move |sample| {
                let weight = matcher.weight(sample.draw_index);
                (weight > 0.).then_some(WeightedSample {
                    value: sample.value,
                    weight,
                })
            })
        })
        .collect()
}

fn shared_plate_positions(source: &[u32], target: &[u32]) -> Vec<(usize, usize)> {
    shared_dimension_positions(source, target)
}

fn project_context_path(
    path: &[usize],
    shared: &[(usize, usize)],
    use_source_positions: bool,
) -> Vec<usize> {
    shared
        .iter()
        .map(|(source, target)| {
            path[if use_source_positions {
                *source
            } else {
                *target
            }]
        })
        .collect()
}

pub(super) fn unweighted_samples(samples: &[PosteriorSample]) -> Vec<WeightedSample> {
    samples
        .iter()
        .map(|sample| WeightedSample {
            value: sample.value,
            weight: 1.0,
        })
        .collect()
}

pub(super) fn observed_samples(values: &[f64]) -> Vec<PosteriorSample> {
    values
        .iter()
        .enumerate()
        .map(|(row, &value)| PosteriorSample {
            draw_index: row,
            value,
        })
        .collect()
}

pub(super) fn linked_observed_samples(
    samples: &[PosteriorSample],
    owner_plate_id: u32,
    plate_selections: Option<&PlateIndexSelections>,
) -> Vec<WeightedSample> {
    samples
        .iter()
        .filter(|sample| {
            plate_instance_is_selected(&[owner_plate_id], &[sample.draw_index], plate_selections)
        })
        .map(|sample| WeightedSample {
            value: sample.value,
            weight: 1.0,
        })
        .collect()
}

pub(super) fn selected_instances(
    samples: &[HistogramSample],
    instance_paths: &[Vec<usize>],
    lower: f64,
    upper: f64,
) -> HashMap<Vec<usize>, HashSet<usize>> {
    let mut selected = HashMap::<Vec<usize>, HashSet<usize>>::new();
    for sample in samples
        .iter()
        .filter(|sample| sample.value >= lower && sample.value <= upper)
    {
        selected
            .entry(instance_paths[sample.instance].clone())
            .or_default()
            .insert(sample.draw_index);
    }
    selected
}

#[cfg(test)]
pub(super) fn build_joint_samples(
    x_instances: &[NodeInstanceSamples],
    x_plate_ids: &[u32],
    y_instances: &[NodeInstanceSamples],
    y_plate_ids: &[u32],
) -> (Vec<JointSample>, Vec<u32>, Vec<Vec<usize>>) {
    let shared = shared_plate_positions(x_plate_ids, y_plate_ids);
    let mut context_plate_ids = x_plate_ids.to_vec();
    context_plate_ids.extend(
        y_plate_ids
            .iter()
            .filter(|plate| !x_plate_ids.contains(plate))
            .copied(),
    );
    let mut context_paths = Vec::<Vec<usize>>::new();
    let mut context_lookup = HashMap::<Vec<usize>, usize>::new();
    let mut points = Vec::new();

    for x_instance in x_instances {
        for y_instance in y_instances {
            if shared
                .iter()
                .any(|(x, y)| x_instance.indices[*x] != y_instance.indices[*y])
            {
                continue;
            }
            let mut context = x_instance.indices.clone();
            context.extend(
                y_plate_ids
                    .iter()
                    .enumerate()
                    .filter(|(_, plate)| !x_plate_ids.contains(plate))
                    .map(|(index, _)| y_instance.indices[index]),
            );
            let context_instance = *context_lookup.entry(context.clone()).or_insert_with(|| {
                context_paths.push(context);
                context_paths.len() - 1
            });
            let y_by_draw = y_instance
                .samples
                .iter()
                .map(|sample| (sample.draw_index, sample.value))
                .collect::<HashMap<_, _>>();
            points.extend(x_instance.samples.iter().filter_map(|x| {
                Some(JointSample {
                    context_instance,
                    draw_index: x.draw_index,
                    x: x.value,
                    y: *y_by_draw.get(&x.draw_index)?,
                })
            }));
        }
    }
    (points, context_plate_ids, context_paths)
}

pub(super) fn point_in_polygon(point: Vec2, polygon: &[Vec2]) -> bool {
    if polygon.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut previous = polygon.len() - 1;
    for current in 0..polygon.len() {
        let a = polygon[current];
        let b = polygon[previous];
        if ((a.y > point.y) != (b.y > point.y))
            && point.x < (b.x - a.x) * (point.y - a.y) / (b.y - a.y) + a.x
        {
            inside = !inside;
        }
        previous = current;
    }
    inside
}

#[cfg(test)]
pub(super) fn sample_is_selected(
    context_plate_ids: &[u32],
    context_path: &[usize],
    draw_index: usize,
    selections: Option<&SampleSelections>,
    plate_selections: Option<&PlateIndexSelections>,
) -> bool {
    plate_instance_is_selected(context_plate_ids, context_path, plate_selections)
        || selections.is_some_and(|selections| {
            selections.entries.iter().any(|selection| {
                let shared =
                    shared_plate_positions(&selection.context_plate_ids, context_plate_ids);
                let target_key = project_context_path(context_path, &shared, false);
                selection.draws_by_instance.iter().any(|(path, draws)| {
                    draws.contains(&draw_index)
                        && project_context_path(path, &shared, true) == target_key
                })
            })
        })
}

/// Project a linked selection once per row, without expanding any posterior values.
/// Paths in the same context are unioned before their weights are averaged.
pub(super) struct RowSelection<'a> {
    groups: Vec<(usize, Vec<Vec<RowMatch<'a>>>)>,
    plate_selected: bool,
}
enum RowMatch<'a> {
    Draws(&'a HashSet<usize>),
    Category {
        node: u32,
        class: usize,
        data: &'a super::categorical::CategoryData,
        row: usize,
    },
}
impl RowMatch<'_> {
    fn contains(&self, draw: usize) -> bool {
        match self {
            Self::Draws(set) => set.contains(&draw),
            Self::Category {
                class, data, row, ..
            } => data
                .draws
                .get(draw)
                .is_some_and(|values| values[*row] == *class as f64),
        }
    }
    fn len(&self) -> usize {
        match self {
            Self::Draws(set) => set.len(),
            Self::Category {
                class, data, row, ..
            } => data.counts[row * data.classes + class] as usize,
        }
    }
    fn end(&self) -> usize {
        match self {
            Self::Draws(set) => set.iter().max().map_or(0, |n| n + 1),
            Self::Category { data, .. } => data.draws.len(),
        }
    }
}
fn union_count(sets: &[RowMatch<'_>]) -> usize {
    match sets {
        [] => 0,
        [only] => only.len(),
        _ if sets.iter().all(|s| matches!(s, RowMatch::Draws(_))) => sets
            .iter()
            .flat_map(|s| match s {
                RowMatch::Draws(draws) => draws.iter(),
                _ => unreachable!(),
            })
            .copied()
            .collect::<HashSet<_>>()
            .len(),
        [RowMatch::Category { node, .. }, ..]
            if sets
                .iter()
                .all(|s| matches!(s, RowMatch::Category { node: n, .. } if n == node)) =>
        {
            let mut seen = HashSet::new();
            sets.iter()
                .filter(|s| match s {
                    RowMatch::Category { class, .. } => seen.insert(*class),
                    _ => false,
                })
                .map(RowMatch::len)
                .sum()
        }
        _ => (0..sets.iter().map(RowMatch::end).max().unwrap_or(0))
            .filter(|&draw| sets.iter().any(|s| s.contains(draw)))
            .count(),
    }
}
impl RowSelection<'_> {
    pub fn weight(&self, draw: usize) -> f64 {
        if self.plate_selected {
            return 1.;
        }
        self.groups
            .iter()
            .map(|(count, paths)| {
                paths
                    .iter()
                    .filter(|sets| sets.iter().any(|set| set.contains(draw)))
                    .count() as f64
                    / *count as f64
            })
            .fold(0., f64::max)
    }
}

pub(super) fn row_selection<'a>(
    selections: Option<&'a SampleSelections>,
    plates: Option<&PlateIndexSelections>,
    target_plates: &[u32],
    target_path: &[usize],
) -> RowSelection<'a> {
    let mut groups: HashMap<(&[u32], &[Vec<usize>]), Vec<&SampleSelection>> = HashMap::new();
    for entry in selections.into_iter().flat_map(|s| &s.entries) {
        groups
            .entry((&entry.context_plate_ids, &entry.context_instance_paths))
            .or_default()
            .push(entry);
    }
    let groups = groups
        .into_iter()
        .filter_map(|((source_plates, paths), entries)| {
            let shared = shared_plate_positions(source_plates, target_plates);
            let key = project_context_path(target_path, &shared, false);
            let paths = paths
                .iter()
                .filter(|path| project_context_path(path, &shared, true) == key)
                .collect::<Vec<_>>();
            let count = paths.len();
            (count > 0).then(|| {
                (
                    count,
                    paths
                        .into_iter()
                        .map(|path| {
                            entries
                                .iter()
                                .filter_map(|e| {
                                    if let SelectionSource::Category {
                                        node_id,
                                        class,
                                        data,
                                    } = &e.source
                                    {
                                        let row = path
                                            .iter()
                                            .zip(&data.extents)
                                            .fold(0, |index, (axis, extent)| index * extent + axis);
                                        Some(RowMatch::Category {
                                            node: *node_id,
                                            class: *class,
                                            data,
                                            row,
                                        })
                                    } else {
                                        e.draws_by_instance.get(path).map(RowMatch::Draws)
                                    }
                                })
                                .collect()
                        })
                        .collect(),
                )
            })
        })
        .collect();
    RowSelection {
        groups,
        plate_selected: plate_instance_is_selected(target_plates, target_path, plates),
    }
}

impl RowSelection<'_> {
    /// Whole categories sum cached row counts; arbitrary unions retain exact draw matching.
    pub fn total_weight(&self) -> f64 {
        if let [(count, paths)] = self.groups.as_slice() {
            return paths.iter().map(|sets| union_count(sets)).sum::<usize>() as f64
                / *count as f64;
        }
        let end = self
            .groups
            .iter()
            .flat_map(|(_, paths)| paths)
            .flat_map(|sets| sets)
            .map(RowMatch::end)
            .max()
            .unwrap_or(0);
        (0..end).map(|draw| self.weight(draw)).sum()
    }
}

/// Observations occur once per owner row. Linked posterior membership is a
/// probability, rather than a duplicate observation for every matching draw.
#[derive(Default)]
pub(crate) struct ObservedLinkCache {
    rows: HashMap<(u32, usize), ObservedRowWeights>,
}
struct ObservedRowWeights {
    anchor: Option<std::sync::Arc<[f64]>>,
    revision: u32,
    masses: Vec<f64>,
    processed: usize,
}
impl ObservedLinkCache {
    pub(super) fn samples(
        &mut self,
        samples: &[PosteriorSample],
        owner: u32,
        selections: Option<&SampleSelections>,
        plates: Option<&PlateIndexSelections>,
        results: Option<&crate::bayesian_core::InferenceResult>,
        revision: u32,
    ) -> Vec<WeightedSample> {
        if let Some(selected) = selections.filter(|s| !s.entries.is_empty()) {
            let first = &selected.entries[0];
            if let SelectionSource::Category { node_id, data, .. } = &first.source {
                if selected.entries.iter().all(|entry| matches!(&entry.source, SelectionSource::Category { node_id: id, .. } if id == node_id)) {
                    if let Some(axis) = first.context_plate_ids.iter().position(|&id| id == owner) {
                        let mut counts = vec![vec![0.; data.classes]; samples.len()];
                        for (flat, path) in first.context_instance_paths.iter().enumerate() {
                            if let Some(row) = counts.get_mut(path[axis]) {
                                for class in 0..data.classes { row[class] += data.counts[flat * data.classes + class] as f64; }
                            }
                        }
                        return samples.iter().filter_map(|sample| {
                            let class = counts.get(sample.draw_index).and_then(|row| super::class_stack::most_likely_class(row));
                            let included = class.is_some_and(|class| selected.entries.iter().any(|e| matches!(&e.source, SelectionSource::Category { class: c, .. } if *c == class)))
                                || plates.is_some_and(|p| p.contains(owner, sample.draw_index));
                            included.then_some(WeightedSample { value: sample.value, weight: 1. })
                        }).collect();
                    }
                }
            }
        }
        if selections.is_none_or(|s| s.entries.is_empty()) || results.is_none() {
            return linked_observed_samples(samples, owner, plates);
        }
        let results = results.unwrap();
        let anchor = results
            .samples_by_node
            .iter()
            .min_by_key(|(id, _)| *id)
            .and_then(|(_, draws)| draws.first())
            .cloned();
        let key = (owner, samples.len());
        let reset = self.rows.get(&key).is_none_or(|cache| {
            cache.revision != revision
                || cache.processed > results.n_samples
                || match (&cache.anchor, &anchor) {
                    (Some(a), Some(b)) => !std::sync::Arc::ptr_eq(a, b),
                    (None, None) => false,
                    _ => true,
                }
        });
        if reset {
            let masses = samples
                .iter()
                .map(|sample| {
                    row_selection(selections, None, &[owner], &[sample.draw_index]).total_weight()
                })
                .collect();
            self.rows.insert(
                key,
                ObservedRowWeights {
                    anchor,
                    revision,
                    masses,
                    processed: results.n_samples,
                },
            );
        }
        let cache = self.rows.get_mut(&key).unwrap();
        if cache.processed < results.n_samples {
            for (row, sample) in samples.iter().enumerate() {
                let matcher = row_selection(selections, None, &[owner], &[sample.draw_index]);
                for draw in cache.processed..results.n_samples {
                    cache.masses[row] += matcher.weight(draw);
                }
            }
            cache.processed = results.n_samples;
        }
        samples
            .iter()
            .enumerate()
            .filter_map(|(row, sample)| {
                let weight = if plates.is_some_and(|p| p.contains(owner, sample.draw_index)) {
                    1.
                } else if results.n_samples > 0 {
                    (cache.masses[row] / results.n_samples as f64).clamp(0., 1.)
                } else {
                    0.
                };
                (weight > 0.).then_some(WeightedSample {
                    value: sample.value,
                    weight,
                })
            })
            .collect()
    }
}
