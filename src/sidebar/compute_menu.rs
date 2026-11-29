use super::{
    link_params::{apply_observed_scalar_labels, build_link_param_selector, get_ents_and_labels},
    *,
};
use bevy::prelude::*;

impl SidebarContent for ComputeNode {
    fn build(
        &self,
        mut commands: &mut Commands,
        sidebar_entity: Entity,
        node_data: &Query<(
            Option<&RandomNode>,
            Option<&ScalarNode>,
            Option<&ComputeNode>,
            Option<&VectorNode>,
        )>,
        finished_links: Query<(Entity, &mut GraphLink), Without<UnfinishedLink>>,
        node: Entity,
        _observed: bool,
        observed_columns: &std::collections::HashMap<Entity, String>,
    ) {
        commands.entity(sidebar_entity).with_child(divider());
        available_links(
            &mut commands,
            &node_data,
            &finished_links,
            sidebar_entity,
            node,
            observed_columns,
        );
        commands.entity(sidebar_entity).with_child(divider());

        commands
            .entity(sidebar_entity)
            .with_child(dropdown::label("Operation:"));
        let context_menu = commands
            .spawn(dropdown::selector(
                "operation_context_menu",
                self.operation.name(),
            ))
            .observe(|mut event: On<Pointer<Press>>, mut commands: Commands| {
                event.propagate(false);
                println!("Clicked context menu");
                debug!("click: {}", event.pointer_location.position);

                commands.trigger(OpenOperationMenu {
                    pos: event.pointer_location.position,
                });
            })
            .id();
        commands.entity(sidebar_entity).add_child(context_menu);
        commands.entity(sidebar_entity).with_child(divider());
        let mut link_labels = get_ents_and_labels(commands, node_data, &finished_links, node);
        apply_observed_scalar_labels(&mut link_labels, node_data, observed_columns);
        if self.operation == Operation::Multiplex {
            commands.entity(sidebar_entity).with_child(dropdown::label(
                "Select a Categorical node, then map each class to an incoming input.",
            ));
        }
        for (i, _param) in self.params.iter().enumerate() {
            let row = build_link_param_selector(
                commands,
                link_labels.clone(),
                self.params.clone(),
                i,
                &sidebar_entity,
            );
            if self.operation == Operation::Collect {
                collect_menu::build_input_actions(commands, row, node, i, self.params.len());
            }
        }
        if self.operation == Operation::Collect {
            collect_menu::build_add_input(commands, sidebar_entity, node);
        }
        commands.entity(sidebar_entity).with_child(divider());
    }
}

pub fn on_open_operation_menu(event: On<OpenOperationMenu>, mut commands: Commands) {
    commands.trigger(CloseContextMenus);
    commands
        .spawn((
            Name::new("operation selector"),
            crate::sidebar::dropdown::panel(event.pos),
        ))
        .observe(scroll::scroll_panel)
        .observe(on_select_operation)
        .with_children(|menu| {
            for operation in Operation::ALL.iter().filter(|op| !vector_only(**op)) {
                menu.spawn(context_item(operation.name()));
            }
            menu.spawn(dropdown::section("Vector nodes only"));
            for operation in Operation::ALL.iter().filter(|op| vector_only(**op)) {
                menu.spawn(context_item(operation.name()));
            }
        });
}

fn on_select_operation(
    mut event: On<Pointer<Press>>,
    menu_items: Query<&ContextMenuItem>,
    selected: Option<Single<Entity, (With<Selected>, With<ComputeNode>)>>,
    mut commands: Commands,
    inference_results: Option<Res<crate::bevy_to_fugue::InferenceResultResource>>,
) {
    event.propagate(false);
    let (Some(selected), Ok(item)) = (selected, menu_items.get(event.original_event_target()))
    else {
        return;
    };
    let Some(operation) = Operation::ALL
        .iter()
        .copied()
        .find(|op| op.name() == item.0)
    else {
        return;
    };
    let edit = super::pending_edit::SidebarEdit::Operation(*selected, operation);
    let pending = edit.clone();
    if global::graph_change_requires_confirmation(
        &mut commands,
        inference_results.as_deref(),
        Some(event.pointer_location.position),
        move |world| pending.apply(world),
    ) {
        return;
    }
    commands.queue(edit);
}

fn vector_only(operation: Operation) -> bool {
    operation.requires_vector() || operation == Operation::Index
}
