//! Posterior class memberships, binned without expanding rows into draws.
use super::*;

pub(super) struct ClassStack {
    /// One vector of class masses per histogram bin.
    pub bins: Vec<Vec<f64>>,
}

/// Ties consistently choose the lowest class ID.
pub(super) fn most_likely_class(counts: &[f64]) -> Option<usize> {
    counts
        .iter()
        .enumerate()
        .max_by(|(a, x), (b, y)| x.total_cmp(y).then_with(|| b.cmp(a)))
        .filter(|(_, count)| **count > 0.)
        .map(|(class, _)| class)
}

pub(super) fn class_color(class: usize) -> Color {
    const COLORS: [[f32; 3]; 8] = [
        [0.24, 0.52, 0.88],
        [0.95, 0.52, 0.20],
        [0.25, 0.72, 0.48],
        [0.67, 0.40, 0.82],
        [0.91, 0.34, 0.43],
        [0.18, 0.72, 0.77],
        [0.80, 0.69, 0.23],
        [0.80, 0.46, 0.65],
    ];
    if let Some(rgb) = COLORS.get(class) {
        Color::srgb(rgb[0], rgb[1], rgb[2])
    } else {
        Color::hsl((class as f32 * 137.508) % 360., 0.65, 0.58)
    }
}

pub(super) fn spawn_segments(commands: &mut Commands, slot: Entity, masses: &[f64], maximum: f64) {
    let mut bottom = 0.;
    for (class, &mass) in masses.iter().enumerate() {
        let height = if maximum > 0. {
            (mass / maximum * 100.) as f32
        } else {
            0.
        };
        commands.entity(slot).with_child((
            Name::new(format!("inferred_class_segment_{class}")),
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                left: px(0.),
                bottom: percent(bottom),
                width: percent(100.),
                height: percent(height),
                ..default()
            },
            BackgroundColor(class_color(class)),
            ZIndex(1),
        ));
        bottom += height;
    }
}

pub(super) fn spawn_legend(commands: &mut Commands, classes: usize) -> Entity {
    let legend = commands
        .spawn((
            Name::new("inferred_class_legend"),
            Node {
                flex_wrap: FlexWrap::Wrap,
                column_gap: px(10.),
                row_gap: px(4.),
                flex_shrink: 0.,
                ..default()
            },
        ))
        .id();
    for class in 0..classes {
        let item = commands
            .spawn((
                Node {
                    align_items: AlignItems::Center,
                    column_gap: px(4.),
                    ..default()
                },
                children![
                    (
                        Pickable::IGNORE,
                        Node {
                            width: px(10.),
                            height: px(10.),
                            ..default()
                        },
                        BackgroundColor(class_color(class))
                    ),
                    (
                        Pickable::IGNORE,
                        Text::new(format!("Class {class}")),
                        TextFont {
                            font_size: FontSize::Px(11.),
                            ..text_font()
                        },
                        TextColor(Color::WHITE)
                    ),
                ],
            ))
            .id();
        commands.entity(legend).add_child(item);
    }
    legend
}

pub(super) fn observed_stack(
    graph: &GraphIRResource,
    results: &crate::bayesian_core::InferenceResult,
    cache: &mut super::categorical::CategoricalCache,
    observed: u32,
    owner: u32,
    values: &[f64],
    histogram: &Histogram,
    preferred: Option<u32>,
) -> Option<ClassStack> {
    use crate::bayesian_core::NodeIR;
    let eligible = |id: u32| {
        results.samples_by_node.contains_key(&id)
            && graph
                .0
                .node_plate_path(id)
                .is_some_and(|plates| plates.contains(&owner))
            && super::categorical::category_count(graph, id).is_some()
    };
    // Prefer the explicit joint pair, then the closest categorical ancestor.
    let mut chosen = preferred.filter(|&id| eligible(id));
    let mut frontier = vec![observed];
    let mut seen = HashSet::new();
    while chosen.is_none() && !frontier.is_empty() {
        let candidates = frontier
            .iter()
            .copied()
            .filter(|&id| eligible(id))
            .collect::<Vec<_>>();
        if !candidates.is_empty() {
            if candidates.len() == 1 {
                chosen = Some(candidates[0]);
            }
            break;
        }
        frontier = frontier
            .into_iter()
            .filter(|&id| seen.insert(id))
            .flat_map(|id| match &graph.0.graph().nodes[&id] {
                NodeIR::Random { params, .. } | NodeIR::Compute { params, .. } => {
                    params.iter().map(|p| p.from_node).collect::<Vec<_>>()
                }
                _ => Vec::new(),
            })
            .collect();
        frontier.sort_unstable();
        frontier.dedup();
    }
    if chosen.is_none() {
        let candidates = graph
            .0
            .graph()
            .nodes
            .keys()
            .copied()
            .filter(|&id| eligible(id))
            .collect::<Vec<_>>();
        if candidates.len() == 1 {
            chosen = Some(candidates[0]);
        }
    }
    let id = chosen?;
    let classes = super::categorical::category_count(graph, id)?;
    let plates = graph.0.node_plate_path(id)?;
    let (_, _, paths) = cache
        .histogram(id, classes, results, plates, None, None, (0, 0))
        .ok()?;
    let axis = plates.iter().position(|&id| id == owner)?;
    let counts = cache.counts(id);
    let mut rows = vec![vec![0.; classes]; values.len()];
    for (index, path) in paths.iter().enumerate() {
        for class in 0..classes {
            rows[path[axis]][class] += counts[index * classes + class] as f64;
        }
    }
    let mut bins = vec![vec![0.; classes]; histogram.bins.len()];
    for (&value, masses) in values.iter().zip(rows) {
        let total = masses.iter().sum::<f64>();
        if total == 0. {
            continue;
        }
        let bin = (((value - histogram.domain.min) / (histogram.domain.max - histogram.domain.min)
            * bins.len() as f64)
            .floor() as usize)
            .min(bins.len() - 1);
        if let Some(class) = most_likely_class(&masses) {
            bins[bin][class] += 1.;
        }
    }
    Some(ClassStack { bins })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bayesian_core::{GraphIR, InferenceResult, NodeIR, ParamIR, PlateIR, Value};
    use std::sync::Arc;

    fn fixture(overlap: bool) -> (GraphIRResource, InferenceResult) {
        let mut graph = GraphIR::new();
        graph.nodes.insert(1, NodeIR::Scalar { value: 1. });
        graph.nodes.insert(
            2,
            NodeIR::Constant {
                value: Value::RealVector(vec![0.5, 0.5].into()),
            },
        );
        graph.nodes.insert(
            3,
            NodeIR::Random {
                dist_type: "Categorical".into(),
                params: vec![ParamIR { from_node: 2 }],
            },
        );
        graph.nodes.insert(
            4,
            NodeIR::Random {
                dist_type: "Normal".into(),
                params: vec![ParamIR { from_node: 3 }, ParamIR { from_node: 1 }],
            },
        );
        graph.plates.insert(
            9,
            PlateIR {
                id: 9,
                n: 3,
                nodes: vec![3, 4],
                plates: vec![],
                data: HashMap::from([("x".into(), vec![-2., -2., 2.])]),
                mapping: HashMap::from([(4, "x".into())]),
            },
        );
        if overlap {
            graph.plates.insert(
                10,
                PlateIR {
                    id: 10,
                    n: 2,
                    nodes: vec![3, 4],
                    plates: vec![],
                    data: HashMap::new(),
                    mapping: HashMap::new(),
                },
            );
        }
        let compiled = graph.compile().unwrap();
        let draws: Vec<Arc<[f64]>> = if overlap {
            vec![Arc::from(vec![0., 1., 0., 0., 1., 1.])]
        } else {
            vec![Arc::from(vec![0., 0., 1.]), Arc::from(vec![0., 1., 1.])]
        };
        let result = InferenceResult {
            seed: 1,
            n_samples: draws.len(),
            n_warmup: 0,
            samples_by_node: HashMap::from([(3, draws)]),
            node_extents: compiled.posterior_node_extents(),
            node_shapes: compiled.node_shapes().clone(),
            traces: vec![],
        };
        (GraphIRResource(compiled), result)
    }

    #[test]
    fn stacks_assign_uncertain_rows_to_the_most_likely_class_and_preserve_original_bin_totals() {
        let (graph, mut results) = fixture(false);
        let values = [-2., -2., 2.];
        let histogram = build_histogram(&observed_samples(&values), 2).unwrap();
        let mut cache = super::super::categorical::CategoricalCache::default();
        let stack = observed_stack(
            &graph, &results, &mut cache, 4, 9, &values, &histogram, None,
        )
        .unwrap();
        assert_eq!(stack.bins, vec![vec![2., 0.], vec![0., 1.]]);
        for (stack, original) in stack.bins.iter().zip(&histogram.bins) {
            assert_eq!(stack.iter().sum::<f64>(), original.count);
        }
        results
            .samples_by_node
            .get_mut(&3)
            .unwrap()
            .push(Arc::from(vec![1., 1., 0.]));
        results.n_samples += 1;
        let stack = observed_stack(
            &graph, &results, &mut cache, 4, 9, &values, &histogram, None,
        )
        .unwrap();
        assert_eq!(stack.bins, vec![vec![1., 1.], vec![0., 1.]]);
    }

    #[test]
    fn observed_panel_renders_all_classes_and_a_legend_without_a_selection() {
        let (graph, results) = fixture(false);
        let mut app = App::new();
        app.insert_resource(graph)
            .insert_resource(InferenceResultResource(results))
            .insert_resource(HistogramBinCount(2))
            .add_observer(open_histogram_panel);
        app.world_mut().trigger(OpenHistogramPanel {
            subject: HistogramSubject::ObservedData(4),
            clear_toasts: false,
        });
        app.world_mut().flush();
        let mut names = app.world_mut().query::<(&Name, &Node)>();
        assert_eq!(
            names
                .iter(app.world())
                .filter(|(name, _)| name.as_str().starts_with("inferred_class_segment_"))
                .count(),
            4
        );
        assert_eq!(
            names
                .iter(app.world())
                .filter(|(name, _)| name.as_str() == "inferred_class_legend")
                .count(),
            1
        );
        let plot = app
            .world_mut()
            .query::<&HistogramPlot>()
            .single(app.world())
            .unwrap();
        assert_eq!(plot.samples.len(), 3);
        assert!(plot.highlighted_bins.is_none());
        assert!(!app.world().contains_resource::<SampleSelections>());
    }

    #[test]
    fn stacks_average_broadcast_axes_without_duplicating_observations() {
        let (graph, results) = fixture(true);
        let values = [-2., -2., 2.];
        let histogram = build_histogram(&observed_samples(&values), 2).unwrap();
        let stack = observed_stack(
            &graph,
            &results,
            &mut super::super::categorical::CategoricalCache::default(),
            4,
            9,
            &values,
            &histogram,
            None,
        )
        .unwrap();
        assert_eq!(stack.bins, vec![vec![2., 0.], vec![0., 1.]]);
        assert_eq!(stack.bins.iter().flatten().sum::<f64>(), 3.);
    }
}
