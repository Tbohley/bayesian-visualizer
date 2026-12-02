use super::*;
use bevy::{
    input_focus::{FocusLost, InputFocus},
    prelude::*,
    text::EditableText,
};

#[derive(Component)]
pub(crate) struct ScalarValueTarget {
    node: Entity,
    submitted: String,
}

#[derive(Event)]
pub(crate) struct CommitScalarValue {
    node: Entity,
    text: String,
}

impl SidebarContent for ScalarNode {
    fn build(
        &self,
        commands: &mut Commands,
        sidebar_entity: Entity,
        _node_data: &Query<(
            Option<&RandomNode>,
            Option<&ScalarNode>,
            Option<&ComputeNode>,
            Option<&VectorNode>,
        )>,
        _finished_links: Query<(Entity, &mut GraphLink), Without<UnfinishedLink>>,
        node: Entity,
        observed: bool,
        _observed_columns: &std::collections::HashMap<Entity, String>,
    ) {
        add_node_name_field(commands, sidebar_entity, self.name.as_deref());
        commands.entity(sidebar_entity).with_child(divider());

        let value_box = commands
            .spawn((
                Node {
                    width: percent(100.),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(1.),
                    margin: px(8.).bottom(),
                    ..default()
                },
                Name::new(format!("value_box")),
            ))
            .id();
        commands.entity(sidebar_entity).add_child(value_box);
        commands
            .entity(value_box)
            .with_child(dropdown::label("Value"));

        if observed {
            commands.entity(value_box).with_child((
                Node {
                    width: px(120.),
                    min_height: px(25.),
                    border: px(2).all(),
                    padding: px(4).all(),
                    ..default()
                },
                BorderColor::from(Color::from(SLATE_300)),
                BackgroundColor(dropdown::FIELD_SURFACE),
                Text::new("from data"),
                text_font(),
                TextLayout::no_wrap(),
                Name::new("value_textbox"),
            ));
        } else {
            let field = commands
                .spawn((
                    ScalarValueTextbox,
                    ScalarValueTarget {
                        node,
                        submitted: self.val.to_string(),
                    },
                    Node {
                        width: px(120.),
                        min_height: px(25.),
                        border: px(2).all(),
                        padding: px(4).all(),
                        ..default()
                    },
                    BorderColor::from(Color::from(SLATE_300)),
                    BackgroundColor(dropdown::FIELD_SURFACE),
                    EditableText::new(self.val.to_string()),
                    text_font(),
                    TextLayout::no_wrap(),
                    TextCursorStyle::default(),
                    TabIndex(1),
                    Name::new(format!("value_textbox")),
                ))
                .observe(commit_scalar_on_focus_lost)
                .id();
            commands.entity(value_box).add_child(field);
        }

        commands.entity(sidebar_entity).with_child(divider());
    }
}

// Press happens before Click can select another node and rebuild its sidebar.
pub(crate) fn commit_scalar_on_click_away(
    event: On<Pointer<Press>>,
    mut fields: Query<(Entity, &EditableText, &mut ScalarValueTarget)>,
    parents: Query<&ChildOf>,
    mut commands: Commands,
) {
    if event.event_target() != event.original_event_target() {
        return;
    }
    let clicked = event.original_event_target();
    for (field, text, mut target) in &mut fields {
        if clicked != field
            && !parents
                .iter_ancestors(clicked)
                .any(|parent| parent == field)
        {
            if target.submitted != text.value().to_string() {
                target.submitted = text.value().to_string();
                commands.trigger(CommitScalarValue {
                    node: target.node,
                    text: target.submitted.clone(),
                });
            }
        }
    }
}

fn commit_scalar_on_focus_lost(
    event: On<FocusLost>,
    mut fields: Query<(&EditableText, &mut ScalarValueTarget)>,
    mut commands: Commands,
) {
    if let Ok((text, mut target)) = fields.get_mut(event.entity) {
        if target.submitted != text.value().to_string() {
            target.submitted = text.value().to_string();
            commands.trigger(CommitScalarValue {
                node: target.node,
                text: target.submitted.clone(),
            });
        }
    }
}

fn parse_scalar_value(text: &str, integer: bool) -> Option<f64> {
    if integer {
        text.trim()
            .parse::<i64>()
            .ok()
            .filter(|value| value.unsigned_abs() <= 9_007_199_254_740_991)
            .map(|value| value as f64)
    } else {
        text.trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
    }
}

pub(crate) fn commit_scalar_value(
    event: On<CommitScalarValue>,
    mut nodes: Query<(&mut ScalarNode, Has<IntegerScalar>)>,
    labels: Query<(Entity, &NodeLabel, &ChildOf)>,
    mut commands: Commands,
    results: Option<Res<crate::bevy_to_fugue::InferenceResultResource>>,
) {
    let Ok((mut node, integer)) = nodes.get_mut(event.node) else {
        return;
    };
    let Some(value) = parse_scalar_value(&event.text, integer) else {
        commands.trigger(crate::ui::ErrorToast {
            text: if integer {
                "Enter a whole integer in +/-9007199254740991."
            } else {
                "Enter a finite real number."
            }
            .into(),
            color: ERR_COLOR,
        });
        return;
    };
    if node.val == value {
        return;
    }
    let pending = super::pending_edit::SidebarEdit::Scalar(event.node, value);
    if global::graph_change_requires_confirmation(
        &mut commands,
        results.as_deref(),
        None,
        move |world| pending.apply(world),
    ) {
        return;
    }
    node.val = value;
    let label = node.name.clone().unwrap_or_else(|| format!("{value:.1}"));
    replace_scalar_label(&mut commands, event.node, label, &labels);
    // Retain the field and the next control's focus when committing on blur.
}

// Submit the new param when Enter is pressed
pub fn on_enter_clicked(
    input_focus: Res<InputFocus>,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    mut scalar_textboxes: Query<
        (&mut EditableText, &Name, Option<&mut ScalarValueTarget>),
        (
            With<ScalarValueTextbox>,
            Without<NodeNameTextbox>,
            Without<PlateNTextbox>,
        ),
    >,
    node_name_textboxes: Query<
        &EditableText,
        (
            With<NodeNameTextbox>,
            Without<ScalarValueTextbox>,
            Without<PlateNTextbox>,
        ),
    >,
    mut plate_textboxes: Query<
        (&mut EditableText, &Name),
        (
            With<PlateNTextbox>,
            Without<ScalarValueTextbox>,
            Without<NodeNameTextbox>,
        ),
    >,
    selected_scalar: Option<Single<(Entity, &mut ScalarNode, &Selected)>>,
    selected_random: Option<Single<Entity, (With<RandomNode>, With<Selected>)>>,
    selected_vector: Option<Single<Entity, (With<VectorNode>, With<Selected>)>>,
    integer_scalars: Query<(), With<IntegerScalar>>,
    selected_plate: Option<Single<(Entity, &mut Plate, &Selected)>>,
    labels: Query<(Entity, &NodeLabel, &ChildOf)>,
    mut commands: Commands,
    inference_results: Option<Res<crate::bevy_to_fugue::InferenceResultResource>>,
) {
    if !keyboard_input.just_pressed(KeyCode::Enter) {
        return;
    }
    let Some(focused_entity) = input_focus.get() else {
        return;
    };

    if let Ok(text_input) = node_name_textboxes.get(focused_entity) {
        let entity = selected_random
            .map(|selected| *selected)
            .or_else(|| selected_scalar.as_ref().map(|selected| selected.0))
            .or_else(|| selected_vector.map(|selected| *selected));
        if let Some(entity) = entity {
            commands.trigger(SetNodeName {
                entity,
                name: text_input.value().to_string(),
            });
        }
        return;
    }

    // Scalar-node value behavior
    if let Ok((text_input, _name, target)) = scalar_textboxes.get_mut(focused_entity) {
        if let Some(mut target) = target {
            target.submitted = text_input.value().to_string();
        }
        let Some(single) = selected_scalar else {
            return;
        };
        let (scalar_entity, mut scalar_node, _selected) = single.into_inner();
        let num = parse_scalar_value(
            &text_input.value().to_string(),
            integer_scalars.contains(scalar_entity),
        );
        match num {
            Some(f)
                if f.is_finite()
                    && (!integer_scalars.contains(scalar_entity)
                        || (f.fract() == 0. && f.abs() <= 9_007_199_254_740_991.)) =>
            {
                let pending = super::pending_edit::SidebarEdit::Scalar(scalar_entity, f);
                if global::graph_change_requires_confirmation(
                    &mut commands,
                    inference_results.as_deref(),
                    None,
                    move |world| pending.apply(world),
                ) {
                    return;
                }
                scalar_node.val = f;
                let label = scalar_node
                    .name
                    .clone()
                    .unwrap_or_else(|| format!("{f:.1}"));
                replace_scalar_label(&mut commands, scalar_entity, label, &labels);
                commands.trigger(ReloadSidebar);
            }
            _ => {
                commands.trigger(crate::ui::ErrorToast {
                    text: if integer_scalars.contains(scalar_entity) {
                        "Enter a whole integer in +/-9007199254740991."
                    } else {
                        "Enter a finite real number."
                    }
                    .into(),
                    color: ERR_COLOR,
                });
            }
        }
    }
    // Plate behavior
    if let Ok((mut text_input, _name)) = plate_textboxes.get_mut(focused_entity) {
        let Some(single) = selected_plate else {
            return;
        };
        let (plate_entity, mut plate_node, _selected) = single.into_inner();
        let num = text_input.value().to_string().parse::<usize>();
        match num {
            Ok(f) if f > 0 => {
                let pending = super::pending_edit::SidebarEdit::PlateSize(plate_entity, f);
                if global::graph_change_requires_confirmation(
                    &mut commands,
                    inference_results.as_deref(),
                    None,
                    move |world| pending.apply(world),
                ) {
                    return;
                }
                plate_node.data.n = f;
                commands.trigger(ReloadSidebar);
            }
            _ => {
                println!("Plate size must be a positive integer!");
                text_input.clear();
            }
        }
    }
}

#[derive(Event, Clone)]
pub struct ToggleScalarType(pub Entity);
pub(super) fn add_scalar_type_toggle(
    commands: &mut Commands,
    sidebar: Entity,
    node: Entity,
    integer: bool,
) {
    let button = plate_menu::selector_button(
        commands,
        "scalar_type_toggle",
        if integer { "Integer" } else { "Real" },
    )
    .observe(
        move |mut event: On<Pointer<Click>>, mut commands: Commands| {
            event.propagate(false);
            commands.trigger(ToggleScalarType(node));
        },
    )
    .id();
    commands.entity(sidebar).add_child(button);
}
pub fn toggle_scalar_type(
    event: On<ToggleScalarType>,
    mut scalars: Query<(&mut ScalarNode, Has<IntegerScalar>)>,
    mut commands: Commands,
    inference: Option<Res<crate::bevy_to_fugue::InferenceResultResource>>,
) {
    let Ok((mut scalar, integer)) = scalars.get_mut(event.0) else {
        return;
    };
    if !integer
        && (scalar.val.fract() != 0.
            || !scalar.val.is_finite()
            || scalar.val.abs() > 9_007_199_254_740_991.)
    {
        commands.trigger(crate::ui::ErrorToast {
            text: "Integer constants must be whole numbers in the exact range +/-9007199254740991."
                .into(),
            color: ERR_COLOR,
        });
        return;
    }
    if global::graph_change_requires_confirmation(&mut commands, inference.as_deref(), None, {
        let edit = event.event().clone();
        move |world| world.trigger(edit)
    }) {
        return;
    }
    scalar.set_changed();
    if integer {
        commands.entity(event.0).remove::<IntegerScalar>();
    } else {
        commands.entity(event.0).insert(IntegerScalar);
    }
    commands.trigger(ReloadSidebar);
}

#[cfg(test)]
#[path = "tests/scalar_menu.rs"]
mod tests;
