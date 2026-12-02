//! Joint posterior plots, heatmaps, and lasso selection.
use super::joint_data::{JointCountCache, JointData};
use super::*;

pub fn open_joint_distribution_view(
    event: On<OpenJointDistributionView>,
    mut commands: Commands,
    results: Option<Res<InferenceResultResource>>,
    graph: Option<Res<GraphIRResource>>,
    selections: Option<Res<SampleSelections>>,
    plate_selections: Option<Res<PlateIndexSelections>>,
    bin_count_setting: Res<HistogramBinCount>,
    old_sidebars: Query<
        (
            Entity,
            Option<&ScrollPosition>,
            Option<&JointDistributionView>,
        ),
        With<LocalSidebar>,
    >,
    old_joint_indicators: Query<(Entity, &ChildOf), With<JointSelectedIndicator>>,
    graph_nodes: Query<(
        Entity,
        &GraphNode,
        Option<&RandomNode>,
        Option<&ScalarNode>,
        Option<&ComputeNode>,
        Option<&GlobalTransform>,
        Option<&Transform>,
    )>,
    node_labels: Query<(&ChildOf, &Text2d), With<NodeLabel>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut cache: Local<JointCountCache>,
    histogram_view: Option<Single<&HistogramView>>,
    class_page: Option<Res<InferredClassPage>>,
) {
    let (Some(results), Some(graph)) = (results, graph) else {
        return;
    };
    // A class-versus-value plot always puts the numeric values on x and classes on y.
    let observed = |id| {
        graph
            .0
            .graph()
            .plates
            .values()
            .any(|plate| plate.mapping.contains_key(&id))
    };
    let (x_node_id, y_node_id) = if super::categorical::category_count(&graph, event.x_node_id)
        .is_some()
        && (super::categorical::category_count(&graph, event.y_node_id).is_none()
            || (observed(event.y_node_id) && !observed(event.x_node_id)))
    {
        (event.y_node_id, event.x_node_id)
    } else {
        (event.x_node_id, event.y_node_id)
    };
    let data = match JointData::new(&graph, &results.0, x_node_id, y_node_id) {
        Ok(data) => data,
        Err(error) => {
            commands.trigger(ErrorToast {
                text: error,
                color: ERR_COLOR,
            });
            return;
        }
    };
    let bins = bin_count_setting.0.clamp(1, MAX_HISTOGRAM_BINS);
    let (Ok(x_axis), Ok(y_axis)) = (
        data.x.histogram(&graph, bins),
        data.y.histogram(&graph, bins),
    ) else {
        return;
    };
    let revision = (
        selections.as_ref().map_or(0, |s| s.last_changed().get()),
        plate_selections
            .as_ref()
            .map_or(0, |s| s.last_changed().get()),
    );
    let summary = cache.summarize(
        &data,
        x_axis,
        y_axis,
        selections.as_deref(),
        plate_selections.as_deref(),
        revision,
    );
    let x_histogram = &summary.x;
    let y_histogram = &summary.y;
    let label = |id, axis: &super::joint_data::JointAxis| {
        if let Some(column) = &axis.observed_column {
            format!("{column} (observed)")
        } else {
            graph_nodes
                .iter()
                .find(|(_, node, ..)| node.0 == id)
                .and_then(|(entity, ..)| {
                    node_labels.iter().find_map(|(parent, text)| {
                        (parent.parent() == entity).then(|| text.0.clone())
                    })
                })
                .unwrap_or_else(|| format!("node#{id}"))
        }
    };
    let x_label_text = label(x_node_id, &data.x);
    let y_label_text = label(y_node_id, &data.y);
    commands.insert_resource(super::selection_stats::SelectionSummary {
        moments: vec![
            (x_label_text.clone(), summary.selected_moments[0]),
            (y_label_text.clone(), summary.selected_moments[1]),
        ],
        total_count: summary.counts.iter().sum::<usize>() as f64,
    });
    let scroll = old_sidebars
        .iter()
        .find_map(|(_, scroll, view)| {
            view.filter(|v| (v.x_node_id, v.y_node_id) == (x_node_id, y_node_id))
                .and(scroll)
                .cloned()
        })
        .unwrap_or_default();
    for (sidebar, _, _) in &old_sidebars {
        commands.entity(sidebar).despawn();
    }
    let source = histogram_view.as_ref().and_then(|view| match view.subject {
        HistogramSubject::Node(id) | HistogramSubject::ObservedData(id) => Some(id),
        _ => None,
    });
    let paired_node = if source == Some(y_node_id) {
        x_node_id
    } else {
        y_node_id
    };
    let paired = graph_nodes
        .iter()
        .find(|(_, node, ..)| node.0 == paired_node);
    let paired_entity = paired.as_ref().map(|(entity, ..)| *entity);
    let mut retained = false;
    for (indicator, parent) in &old_joint_indicators {
        if Some(parent.parent()) == paired_entity && !retained {
            retained = true;
        } else {
            commands.entity(indicator).despawn();
        }
    }
    if !retained {
        if let Some((entity, id, random, scalar, _, global, transform)) = paired {
            let mesh = if let Some(random) = random {
                random_selection_mesh(&random_node_label(random, id.0))
            } else if scalar.is_some() {
                selection_indicator(SCALAR_NODE_RAD)
            } else {
                selection_indicator(COMPUTE_NODE_RAD)
            };
            let local = Transform::from_xyz(0., 0., 1.1);
            let parent = global
                .copied()
                .unwrap_or_else(|| GlobalTransform::from(transform.copied().unwrap_or_default()));
            // Observers may run after transform propagation. Initialize the
            // world position so the first rendered frame cannot appear at zero.
            commands.entity(entity).with_child((
                JointSelectedIndicator,
                Pickable::IGNORE,
                Mesh2d(meshes.add(mesh)),
                MeshMaterial2d(materials.add(SELECTED_SAMPLE_COLOR)),
                local,
                parent.mul_transform(local),
            ));
        }
    }
    let sidebar = commands
        .spawn((
            LocalSidebar,
            JointDistributionView {
                x_node_id: x_node_id,
                y_node_id: y_node_id,
            },
            Node {
                position_type: PositionType::Absolute,
                right: px(0.0),
                top: px(0.0),
                width: px(SIDEBAR_WIDTH),
                height: percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: px(12.0).all(),
                row_gap: px(7.0),
                overflow: Overflow::scroll_y(),
                ..default()
            },
            BackgroundColor(Color::srgb(0.12, 0.13, 0.16)),
            ZIndex(90),
            scroll,
        ))
        .observe(|mut event: On<Pointer<Press>>| event.propagate(false))
        .observe(crate::sidebar::scroll::scroll_panel)
        .id();
    let heading = commands
        .spawn((
            Pickable::IGNORE,
            Text::new(format!("Joint posterior: {x_label_text} & {y_label_text}")),
            TextColor(Color::WHITE),
            TextFont {
                font_size: FontSize::Px(16.0),
                ..text_font()
            },
        ))
        .id();
    let hint = commands
        .spawn((
            Pickable::IGNORE,
            Text::new("Drag a closed shape over the heatmap to add a sample selection."),
            TextColor(Color::srgb(0.72, 0.74, 0.80)),
            TextFont {
                font_size: FontSize::Px(11.0),
                ..text_font()
            },
        ))
        .id();
    let x_label = commands
        .spawn((
            Pickable::IGNORE,
            Text::new(format!(
                "{x_label_text} (x: {:.2} to {:.2})",
                x_histogram.domain.min, x_histogram.domain.max
            )),
            TextColor(Color::WHITE),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..text_font()
            },
        ))
        .id();
    let has_selection = selections.as_ref().is_some_and(|s| !s.entries.is_empty())
        || plate_selections
            .as_ref()
            .is_some_and(|p| !p.ranges_by_plate.is_empty());
    let nx = x_histogram.bins.len();
    let mut x_selected = (0..nx)
        .map(|x| summary.selected.iter().skip(x).step_by(nx).sum::<usize>() as f64)
        .collect::<Vec<_>>();
    let y_selected = summary
        .selected
        .chunks(nx)
        .map(|row| row.iter().sum::<usize>() as f64)
        .collect::<Vec<_>>();
    let class_stack = (!summary.inferred_rows.is_empty()).then(|| {
        let mut bins = vec![vec![0.; y_histogram.bins.len()]; nx];
        let mass = summary.counts.iter().sum::<usize>() as f64 / summary.inferred_rows.len() as f64;
        for row in &summary.inferred_rows {
            if let Some(class) = super::class_stack::most_likely_class(&row.probabilities) {
                let bin = (((row.value - x_histogram.domain.min)
                    / (x_histogram.domain.max - x_histogram.domain.min)
                    * nx as f64)
                    .floor() as usize)
                    .min(nx - 1);
                bins[bin][class] += mass;
            }
        }
        super::class_stack::ClassStack { bins }
    });
    let hard_classes = selections.as_ref().filter(|s| !s.entries.is_empty() && s.entries.iter().all(|e| matches!(&e.source, SelectionSource::Category { node_id, .. } if *node_id == y_node_id)) && plate_selections.as_ref().is_none_or(|p| p.ranges_by_plate.is_empty()));
    if let Some(filter) = hard_classes.filter(|_| !summary.inferred_rows.is_empty()) {
        x_selected.fill(0.);
        let mass = summary.counts.iter().sum::<usize>() as f64 / summary.inferred_rows.len() as f64;
        let mut stats = [super::selection_stats::SelectionMoments::default(); 2];
        for row in &summary.inferred_rows {
            if let Some(class) = super::class_stack::most_likely_class(&row.probabilities) {
                if filter.entries.iter().any(|e| matches!(&e.source, SelectionSource::Category { class: selected, .. } if *selected == class)) {
                    let bin = (((row.value - x_histogram.domain.min) / (x_histogram.domain.max - x_histogram.domain.min) * nx as f64).floor() as usize).min(nx - 1);
                    x_selected[bin] += mass;
                    stats[0].add(row.value,1.); stats[1].add(class as f64,1.);
                }
            }
        }
        commands.insert_resource(super::selection_stats::SelectionSummary {
            moments: vec![
                (x_label_text.clone(), stats[0]),
                (y_label_text.clone(), stats[1]),
            ],
            total_count: summary.inferred_rows.len() as f64,
        });
    }
    let top_hist = spawn_marginal_histogram(
        &mut commands,
        &x_histogram,
        false,
        SELECTION_INDICATOR_COLOR,
        has_selection.then_some(x_selected.as_slice()),
        class_stack.as_ref(),
    );
    let body = commands
        .spawn((
            Name::new("joint_heatmap_body"),
            Node {
                width: percent(100.0),
                height: px(222.0),
                min_height: px(222.0),
                flex_shrink: 0.,
                flex_direction: FlexDirection::Row,
                column_gap: px(5.0),
                ..default()
            },
        ))
        .id();
    let heatmap = spawn_joint_heatmap(
        &mut commands,
        x_node_id,
        y_node_id,
        &data,
        x_histogram,
        y_histogram,
        &summary.counts,
        &summary.selected,
        summary.category_counts.as_deref(),
        selections.as_deref(),
    );
    let right = commands
        .spawn(Node {
            width: px(43.0),
            height: percent(100.0),
            flex_direction: FlexDirection::Column,
            ..default()
        })
        .id();
    let right_hist = spawn_marginal_histogram(
        &mut commands,
        &y_histogram,
        true,
        SELECTED_SAMPLE_COLOR,
        has_selection.then_some(y_selected.as_slice()),
        None,
    );
    commands.entity(right).add_child(right_hist);
    commands.entity(body).add_children(&[heatmap, right]);

    let y_label_row = commands
        .spawn(Node {
            width: px(270.0),
            justify_content: JustifyContent::FlexEnd,
            ..default()
        })
        .id();
    let y_label = commands
        .spawn((
            Pickable::IGNORE,
            Node {
                width: px(43.0),
                ..default()
            },
            Text::new(if y_histogram.kind == HistogramKind::Categorical {
                format!("{y_label_text} (class)")
            } else {
                format!("{y_label_text} (y)")
            }),
            TextColor(Color::WHITE),
            TextFont {
                font_size: FontSize::Px(11.0),
                ..text_font()
            },
            TextLayout::justify(Justify::Center),
        ))
        .id();
    commands.entity(y_label_row).add_child(y_label);
    let mut sidebar_children = vec![heading, hint, x_label];
    if let Some(stack) = &class_stack {
        sidebar_children.push(super::class_stack::spawn_legend(
            &mut commands,
            stack.bins.first().map_or(0, Vec::len),
        ));
    }
    sidebar_children.extend([top_hist, body, y_label_row]);
    if selections
        .as_ref()
        .is_some_and(|selections| !selections.entries.is_empty())
        || plate_selections
            .as_ref()
            .is_some_and(|selections| !selections.ranges_by_plate.is_empty())
    {
        let selected = summary.selected.iter().sum::<usize>();
        let total = summary.counts.iter().sum::<usize>();
        let probability = if total == 0 {
            0.
        } else {
            selected as f64 / total as f64
        };
        let probability_text = commands
            .spawn((
                Pickable::IGNORE,
                Text::new(format!(
                    "P(({x_label_text}, {y_label_text}) in selection) = {probability:.4}"
                )),
                TextColor(Color::WHITE),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..text_font()
                },
            ))
            .id();
        sidebar_children.push(probability_text);
    }
    if let Some(owner) = data
        .x
        .observed_owner
        .filter(|_| !summary.inferred_rows.is_empty())
    {
        let page = class_page
            .as_ref()
            .filter(|p| p.pair == (x_node_id, y_node_id))
            .map_or(0, |p| p.page);
        let table = spawn_inferred_classes(
            &mut commands,
            (x_node_id, y_node_id),
            owner,
            &summary.inferred_rows,
            page,
            plate_selections.as_deref(),
        );
        sidebar_children.push(table);
    }
    commands.entity(sidebar).add_children(&sidebar_children);
}

fn spawn_marginal_histogram(
    commands: &mut Commands,
    histogram: &Histogram,
    horizontal: bool,
    color: Color,
    selected: Option<&[f64]>,
    class_stack: Option<&super::class_stack::ClassStack>,
) -> Entity {
    let bin_extent = if histogram.bins.is_empty() {
        0.0
    } else {
        100.0 / histogram.bins.len() as f32
    };
    let root = commands
        .spawn((
            Name::new(if horizontal {
                "joint_y_marginal"
            } else {
                "joint_x_marginal"
            }),
            Node {
                width: if horizontal {
                    percent(100.0)
                } else {
                    px(222.0)
                },
                height: if horizontal { percent(100.0) } else { px(55.0) },
                min_height: if horizontal { px(0.) } else { px(55.) },
                flex_shrink: 0.,
                flex_direction: if horizontal {
                    FlexDirection::ColumnReverse
                } else {
                    FlexDirection::Row
                },
                align_items: if horizontal {
                    AlignItems::Stretch
                } else {
                    AlignItems::End
                },
                ..default()
            },
        ))
        .id();
    for (index, bin) in histogram.bins.iter().enumerate() {
        let fraction = if histogram.max_count == 0.0 {
            0.0
        } else {
            (bin.count / histogram.max_count) as f32 * 100.0
        };
        let slot = commands
            .spawn(Node {
                width: if horizontal {
                    percent(100.0)
                } else {
                    percent(bin_extent)
                },
                height: if horizontal {
                    percent(bin_extent)
                } else {
                    percent(100.0)
                },
                min_width: px(0.0),
                min_height: px(0.0),
                align_items: if horizontal {
                    AlignItems::Center
                } else {
                    AlignItems::End
                },
                ..default()
            })
            .id();
        let bar = commands
            .spawn((
                Pickable::IGNORE,
                Node {
                    width: if horizontal {
                        percent(fraction)
                    } else {
                        percent(100.0)
                    },
                    height: if horizontal {
                        percent(100.0)
                    } else {
                        percent(fraction)
                    },
                    min_width: if horizontal && bin.count > 0.0 {
                        px(1.0)
                    } else {
                        px(0.0)
                    },
                    min_height: if !horizontal && bin.count > 0.0 {
                        px(1.0)
                    } else {
                        px(0.0)
                    },
                    ..default()
                },
                BackgroundColor(if class_stack.is_some() {
                    Color::NONE
                } else {
                    color
                }),
            ))
            .id();
        commands.entity(slot).add_child(bar);
        if let Some(stack) = class_stack {
            super::class_stack::spawn_segments(
                commands,
                slot,
                &stack.bins[index],
                histogram.max_count,
            );
        }
        if let Some(selected) = selected {
            let fraction = if histogram.max_count > 0. {
                (selected[index] / histogram.max_count * 100.).clamp(0., 100.) as f32
            } else {
                0.
            };
            commands.entity(slot).with_child((
                Name::new("joint_marginal_selection"),
                BorderColor::all(Color::BLACK),
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0.),
                    bottom: px(0.),
                    width: if horizontal {
                        percent(fraction)
                    } else {
                        percent(100.)
                    },
                    height: if horizontal {
                        percent(100.)
                    } else {
                        percent(fraction)
                    },
                    border: px(if class_stack.is_some() && selected[index] > 0. {
                        2.
                    } else {
                        0.
                    })
                    .all(),
                    ..default()
                },
                BackgroundColor(if class_stack.is_some() {
                    Color::srgba(1., 0.94, 0.10, 0.65)
                } else {
                    LINKED_SELECTION_COLOR
                }),
                ZIndex(2),
            ));
        }
        commands.entity(root).add_child(slot);
    }
    root
}

#[allow(clippy::too_many_arguments)]
fn spawn_joint_heatmap(
    commands: &mut Commands,
    x_node_id: u32,
    y_node_id: u32,
    data: &JointData,
    x_histogram: &Histogram,
    y_histogram: &Histogram,
    counts: &[usize],
    selected_counts: &[usize],
    category_counts: Option<&[u64]>,
    selections: Option<&SampleSelections>,
) -> Entity {
    let nx = x_histogram.bins.len();
    let ny = y_histogram.bins.len();
    let selected_cells =
        joint_selection_cells_rect(selected_counts, nx, ny, x_node_id, y_node_id, selections);
    let max_count = counts.iter().copied().max().unwrap_or(1).max(1) as f32;
    let plot = commands
        .spawn((
            JointPlot {
                x_node_id,
                y_node_id,
                x_domain: x_histogram.domain,
                y_domain: y_histogram.domain,
                data: data.clone(),
                category_counts: category_counts.map(|c| c.to_vec()),
            },
            Node {
                width: px(222.0),
                height: px(222.0),
                display: Display::Grid,
                grid_template_columns: vec![RepeatedGridTrack::flex(nx as u16, 1.0)],
                grid_template_rows: vec![RepeatedGridTrack::flex(ny as u16, 1.0)],
                overflow: Overflow::clip(),
                ..default()
            },
            BackgroundColor(Color::srgb(0.90, 0.91, 0.93)),
        ))
        .observe(begin_joint_lasso)
        .observe(update_joint_lasso)
        .observe(finish_joint_lasso)
        .id();
    for screen_y in 0..ny {
        let data_y = ny - 1 - screen_y;
        for x in 0..nx {
            let index = data_y * nx + x;
            let density = counts[index] as f32 / max_count;
            let color = Color::srgb(
                0.90 - density * 0.82,
                0.91 - density * 0.78,
                0.93 - density * 0.60,
            );
            let selected = selected_cells[index];
            let boundary =
                selected.then(|| selected_cell_boundary_rect(&selected_cells, nx, ny, x, data_y));
            let cell = commands
                .spawn((
                    Pickable::IGNORE,
                    Node {
                        width: percent(100.0),
                        height: percent(100.0),
                        // Draw each internal gridline exactly once. A full
                        // sub-pixel border on every cell can round away on
                        // fractional grid tracks or become uneven where two
                        // adjacent borders meet.
                        border: UiRect::new(
                            px(if x > 0 { 1.0 } else { 0.0 }),
                            px(0.0),
                            px(if screen_y > 0 { 1.0 } else { 0.0 }),
                            px(0.0),
                        ),
                        ..default()
                    },
                    BorderColor::all(Color::srgba(0.2, 0.22, 0.28, 0.35)),
                    BackgroundColor(color),
                ))
                .id();
            if y_histogram.kind == HistogramKind::Categorical
                && x == 0
                && data_y % ny.div_ceil(12) == 0
            {
                commands.entity(cell).with_child((
                    Pickable::IGNORE,
                    Text::new(data_y.to_string()),
                    TextColor(Color::BLACK),
                    TextFont {
                        font_size: FontSize::Px(12.),
                        ..text_font()
                    },
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(3),
                        top: px(2),
                        ..default()
                    },
                ));
            }
            if x_histogram.kind == HistogramKind::Categorical
                && screen_y + 1 == ny
                && x % nx.div_ceil(12) == 0
            {
                commands.entity(cell).with_child((
                    Pickable::IGNORE,
                    Text::new(x.to_string()),
                    TextColor(Color::BLACK),
                    TextFont {
                        font_size: FontSize::Px(12.),
                        ..text_font()
                    },
                    Node {
                        position_type: PositionType::Absolute,
                        right: px(3),
                        bottom: px(2),
                        ..default()
                    },
                ));
            }
            if let Some(boundary) = boundary {
                let selection_outline = commands
                    .spawn((
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(0.0),
                            right: px(0.0),
                            top: px(0.0),
                            bottom: px(0.0),
                            border: UiRect::new(
                                px(if boundary.left { 1.8 } else { 0.0 }),
                                px(if boundary.right { 1.8 } else { 0.0 }),
                                px(if boundary.top { 1.8 } else { 0.0 }),
                                px(if boundary.bottom { 1.8 } else { 0.0 }),
                            ),
                            ..default()
                        },
                        BorderColor::all(Color::BLACK),
                        ZIndex(1),
                    ))
                    .id();
                commands.entity(cell).add_child(selection_outline);
            }
            commands.entity(plot).add_child(cell);
        }
    }
    plot
}

#[cfg(test)]
pub(super) fn joint_selection_cells(
    selected_counts: &[usize],
    bins: usize,
    x_node_id: u32,
    y_node_id: u32,
    selections: Option<&SampleSelections>,
) -> Vec<bool> {
    joint_selection_cells_rect(
        selected_counts,
        bins,
        bins,
        x_node_id,
        y_node_id,
        selections,
    )
}

fn joint_selection_cells_rect(
    selected_counts: &[usize],
    nx: usize,
    ny: usize,
    x_node_id: u32,
    y_node_id: u32,
    selections: Option<&SampleSelections>,
) -> Vec<bool> {
    let mut selected = selected_counts
        .iter()
        .map(|&count| count > 0)
        .collect::<Vec<_>>();
    let Some(selections) = selections else {
        return selected;
    };

    // Sample occupancy is intentionally sparse, so it cannot describe the
    // interior of a lasso. Rasterize matching joint polygons into the same
    // data-space grid to produce a closed, continuous selection boundary.
    for polygon in selections
        .entries
        .iter()
        .filter_map(|selection| match &selection.source {
            SelectionSource::Joint {
                x_node_id: x,
                y_node_id: y,
                polygon,
            } if *x == x_node_id && *y == y_node_id => Some(polygon),
            _ => None,
        })
    {
        for data_y in 0..ny {
            for x in 0..nx {
                let cell_center = Vec2::new(
                    (x as f32 + 0.5) / nx as f32,
                    1.0 - (data_y as f32 + 0.5) / ny as f32,
                );
                if point_in_polygon(cell_center, polygon) {
                    selected[data_y * nx + x] = true;
                }
            }
        }
    }
    selected
}

#[cfg(test)]
pub(super) fn selected_cell_boundary(
    selected_cells: &[bool],
    bins: usize,
    x: usize,
    data_y: usize,
) -> SelectedCellBoundary {
    selected_cell_boundary_rect(selected_cells, bins, bins, x, data_y)
}

fn selected_cell_boundary_rect(
    selected_cells: &[bool],
    nx: usize,
    ny: usize,
    x: usize,
    data_y: usize,
) -> SelectedCellBoundary {
    let is_selected = |x: usize, y: usize| selected_cells[y * nx + x];
    SelectedCellBoundary {
        left: x == 0 || !is_selected(x - 1, data_y),
        right: x + 1 == nx || !is_selected(x + 1, data_y),
        top: data_y + 1 == ny || !is_selected(x, data_y + 1),
        bottom: data_y == 0 || !is_selected(x, data_y - 1),
    }
}

fn begin_joint_lasso(
    mut event: On<Pointer<Press>>,
    ui_scale: Res<UiScale>,
    mut commands: Commands,
    plots: Query<
        (
            &ComputedNode,
            &ComputedUiRenderTargetInfo,
            &UiGlobalTransform,
        ),
        With<JointPlot>,
    >,
    dashes: Query<Entity, With<ActiveJointLassoDash>>,
) {
    event.propagate(false);
    if event.button != PointerButton::Primary {
        return;
    }
    let Ok((computed, target, transform)) = plots.get(event.entity) else {
        return;
    };
    let Some(point) = plot_pointer_fractions(
        event.pointer_location.position,
        computed,
        target,
        transform,
        &ui_scale,
    ) else {
        return;
    };
    for dash in &dashes {
        commands.entity(dash).despawn();
    }
    commands.entity(event.entity).insert(JointLasso {
        points: vec![point],
    });
}

fn update_joint_lasso(
    mut event: On<Pointer<Drag>>,
    ui_scale: Res<UiScale>,
    mut commands: Commands,
    dashes: Query<Entity, With<ActiveJointLassoDash>>,
    mut plots: Query<
        (
            &mut JointLasso,
            &ComputedNode,
            &ComputedUiRenderTargetInfo,
            &UiGlobalTransform,
        ),
        With<JointPlot>,
    >,
) {
    event.propagate(false);
    let Ok((mut lasso, computed, target, transform)) = plots.get_mut(event.entity) else {
        return;
    };
    let Some(point) = plot_pointer_fractions(
        event.pointer_location.position,
        computed,
        target,
        transform,
        &ui_scale,
    ) else {
        return;
    };
    if lasso
        .points
        .last()
        .is_some_and(|last| last.distance(point) < 0.012)
    {
        return;
    }
    lasso.points.push(point);
    for dash in &dashes {
        commands.entity(dash).despawn();
    }
    let content_box = computed.content_box();
    spawn_active_lasso_dashes(
        &mut commands,
        event.entity,
        &lasso.points,
        Vec2::new(content_box.width(), content_box.height()),
    );
}

fn spawn_active_lasso_dashes(
    commands: &mut Commands,
    plot: Entity,
    points: &[Vec2],
    plot_size: Vec2,
) {
    const DASH_LENGTH: f32 = 5.0;
    const DASH_GAP: f32 = 4.0;
    const DASH_THICKNESS: f32 = 1.25;

    let pattern_length = DASH_LENGTH + DASH_GAP;
    let mut path_distance = 0.0;
    for points in points.windows(2) {
        let start = points[0];
        let end = points[1];
        let delta_pixels = (end - start) * plot_size;
        let segment_length = delta_pixels.length();
        if segment_length <= f32::EPSILON {
            continue;
        }

        let mut cursor = 0.0;
        while cursor < segment_length {
            let pattern_position = (path_distance + cursor) % pattern_length;
            let drawing_dash = pattern_position < DASH_LENGTH;
            let distance_to_transition = if drawing_dash {
                DASH_LENGTH - pattern_position
            } else {
                pattern_length - pattern_position
            };
            let next_cursor = (cursor + distance_to_transition).min(segment_length);
            if drawing_dash {
                let dash_start = start + (end - start) * (cursor / segment_length);
                let dash_end = start + (end - start) * (next_cursor / segment_length);
                let midpoint = (dash_start + dash_end) * 0.5;
                let dash_length = next_cursor - cursor;
                let angle = delta_pixels.y.atan2(delta_pixels.x);
                let dash = commands
                    .spawn((
                        ActiveJointLassoDash,
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            left: percent(midpoint.x * 100.0),
                            top: percent(midpoint.y * 100.0),
                            width: px(dash_length),
                            height: px(DASH_THICKNESS),
                            ..default()
                        },
                        UiTransform {
                            translation: Val2::px(-dash_length * 0.5, -DASH_THICKNESS * 0.5),
                            rotation: Rot2::radians(angle),
                            ..default()
                        },
                        BackgroundColor(Color::BLACK),
                        ZIndex(5),
                    ))
                    .id();
                commands.entity(plot).add_child(dash);
            }
            cursor = next_cursor;
        }
        path_distance += segment_length;
    }
}

fn finish_joint_lasso(
    mut event: On<Pointer<DragEnd>>,
    mut commands: Commands,
    mut selections: Option<ResMut<SampleSelections>>,
    plots: Query<(&JointPlot, &JointLasso)>,
    dashes: Query<Entity, With<ActiveJointLassoDash>>,
    histogram_view: Option<Single<&HistogramView>>,
    results: Option<Res<InferenceResultResource>>,
) {
    event.propagate(false);
    let Ok((plot, lasso)) = plots.get(event.entity) else {
        return;
    };
    commands.entity(event.entity).remove::<JointLasso>();
    for dash in &dashes {
        commands.entity(dash).despawn();
    }
    if lasso.points.len() < 3 {
        return;
    }
    if let Some(selections) = selections.as_mut() {
        super::joint_data::select_joint_polygon(
            &mut commands,
            plot,
            lasso.points.clone(),
            selections,
        );
        super::categorical::catch_up_categories(selections, results.as_deref());
    } else {
        let mut owned = SampleSelections::default();
        super::joint_data::select_joint_polygon(
            &mut commands,
            plot,
            lasso.points.clone(),
            &mut owned,
        );
        super::categorical::catch_up_categories(&mut owned, results.as_deref());
        commands.insert_resource(owned);
    }
    if let Some(view) = histogram_view {
        reopen_histogram(&mut commands, &view);
    }
    commands.trigger(OpenJointDistributionView {
        x_node_id: plot.x_node_id,
        y_node_id: plot.y_node_id,
    });
}

fn spawn_inferred_classes(
    commands: &mut Commands,
    pair: (u32, u32),
    owner: u32,
    rows: &[super::joint_data::InferredClassRow],
    page: usize,
    selected: Option<&PlateIndexSelections>,
) -> Entity {
    const PAGE_SIZE: usize = 20;
    let page = page.min(rows.len().saturating_sub(1) / PAGE_SIZE);
    let start = page * PAGE_SIZE;
    let end = (start + PAGE_SIZE).min(rows.len());
    let table = commands
        .spawn((
            Name::new("inferred_class_rows"),
            Node {
                width: percent(100.),
                flex_direction: FlexDirection::Column,
                row_gap: px(3),
                flex_shrink: 0.,
                ..default()
            },
        ))
        .id();
    for (text, size) in [
        ("Inferred class per data point".to_string(), 14.),
        (
            "Click a row to link its values and class probabilities.".to_string(),
            11.,
        ),
        ("Row       Value       Class    P(class)".to_string(), 11.),
    ] {
        commands.entity(table).with_child((
            Pickable::IGNORE,
            Text::new(text),
            TextFont {
                font_size: FontSize::Px(size),
                ..text_font()
            },
            TextColor(Color::WHITE),
        ));
    }
    for point in &rows[start..end] {
        let row = point.row;
        let (class, probability) = point
            .probabilities
            .iter()
            .copied()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .unwrap_or((0, 0.));
        let button = commands
            .spawn((
                Name::new(format!("inferred_class_row_{row}")),
                Button,
                Node {
                    width: percent(100.),
                    min_height: px(26),
                    column_gap: px(4),
                    padding: UiRect::axes(px(4), px(3)),
                    align_items: AlignItems::Center,
                    flex_shrink: 0.,
                    ..default()
                },
                BackgroundColor(if selected.is_some_and(|s| s.contains(owner, row)) {
                    LINKED_SELECTION_COLOR
                } else {
                    Color::srgb(0.18, 0.19, 0.23)
                }),
            ))
            .observe(
                move |mut event: On<Pointer<Click>>,
                      mut commands: Commands,
                      mut selections: Option<ResMut<PlateIndexSelections>>,
                      histogram: Option<Single<&HistogramView>>| {
                    event.propagate(false);
                    if event.button != PointerButton::Primary {
                        return;
                    }
                    if let Some(selections) = selections.as_mut() {
                        selections.toggle(owner, row);
                    } else {
                        let mut selections = PlateIndexSelections::default();
                        selections.toggle(owner, row);
                        commands.insert_resource(selections);
                    }
                    if let Some(view) = histogram {
                        reopen_histogram(&mut commands, &view);
                    }
                    commands.trigger(OpenJointDistributionView {
                        x_node_id: pair.0,
                        y_node_id: pair.1,
                    });
                },
            )
            .id();
        for (text, width) in [
            (format!("{}", row + 1), 30.),
            (format!("{:.4}", point.value), 78.),
            (class.to_string(), 42.),
            (format!("{:.1}%", probability * 100.), 62.),
        ] {
            commands.entity(button).with_child((
                Pickable::IGNORE,
                Text::new(text),
                TextFont {
                    font_size: FontSize::Px(12.),
                    ..text_font()
                },
                TextColor(Color::WHITE),
                Node {
                    width: px(width),
                    ..default()
                },
            ));
        }
        commands.entity(table).add_child(button);
    }
    let navigation = commands
        .spawn(Node {
            column_gap: px(6),
            align_items: AlignItems::Center,
            flex_shrink: 0.,
            ..default()
        })
        .id();
    commands.entity(table).add_child(navigation);
    for (label, next, enabled) in [
        ("Previous", page.saturating_sub(1), page > 0),
        ("Next", page + 1, end < rows.len()),
    ] {
        if !enabled {
            continue;
        }
        let button = commands
            .spawn((
                Button,
                Name::new(format!("inferred_class_page_{label}")),
                Node {
                    padding: UiRect::axes(px(6), px(4)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.3, 0.3, 0.35)),
                children![(
                    Pickable::IGNORE,
                    Text::new(label),
                    TextFont {
                        font_size: FontSize::Px(11.),
                        ..text_font()
                    },
                    TextColor(Color::WHITE)
                )],
            ))
            .observe(
                move |mut event: On<Pointer<Click>>, mut commands: Commands| {
                    event.propagate(false);
                    if event.button != PointerButton::Primary {
                        return;
                    }
                    commands.insert_resource(InferredClassPage { pair, page: next });
                    commands.trigger(OpenJointDistributionView {
                        x_node_id: pair.0,
                        y_node_id: pair.1,
                    });
                },
            )
            .id();
        commands.entity(navigation).add_child(button);
    }
    commands.entity(navigation).with_child((
        Pickable::IGNORE,
        Text::new(format!("{}–{} of {}", start + 1, end, rows.len())),
        TextFont {
            font_size: FontSize::Px(11.),
            ..text_font()
        },
        TextColor(Color::WHITE),
    ));
    table
}
