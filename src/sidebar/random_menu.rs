use super::link_params::*;
use super::*;
use crate::nodes::*;
use bevy::prelude::*;

impl SidebarContent for RandomNode {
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
        add_node_name_field(commands, sidebar_entity, self.name.as_deref());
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
            .with_child(dropdown::label("Distribution:"));

        //spawn context menu
        let context_menu = commands
            .spawn(dropdown::selector(
                "distribution_context_menu",
                &self.dist_type,
            ))
            .observe(|mut event: On<Pointer<Press>>, mut commands: Commands| {
                // by default this event would bubble up further leading to the `CloseContextMenus`
                // event being triggered and undoing the opening of one here right away.
                event.propagate(false);
                println!("Clicked context menu");
                debug!("click: {}", event.pointer_location.position);

                commands.trigger(OpenDistributionMenu {
                    pos: event.pointer_location.position,
                });
            })
            .id();

        commands.entity(sidebar_entity).add_child(context_menu);

        commands.entity(sidebar_entity).with_child(divider());

        //HERE is where you need to add context menus per parameter.

        let mut link_labels = get_ents_and_labels(commands, node_data, &finished_links, node);
        apply_observed_scalar_labels(&mut link_labels, node_data, observed_columns);

        for (i, _param) in self.params.iter().enumerate() {
            build_link_param_selector(
                commands,
                link_labels.clone(),
                self.params.clone(),
                i,
                &sidebar_entity,
            );
        }

        commands.entity(sidebar_entity).with_child(divider());
    }
}

fn on_select_distribution(
    mut event: On<Pointer<Press>>,
    menu_items: Query<&ContextMenuItem>,
    selected: Option<Single<Entity, (With<Selected>, With<RandomNode>)>>,
    mut commands: Commands,
    inference_results: Option<Res<crate::bevy_to_fugue::InferenceResultResource>>,
) {
    event.propagate(false);
    let (Some(selected), Ok(item)) = (selected, menu_items.get(event.original_event_target()))
    else {
        return;
    };
    let edit = super::pending_edit::SidebarEdit::Distribution(*selected, item.0.clone());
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

pub fn on_open_distribution_menu(event: On<OpenDistributionMenu>, mut commands: Commands) {
    commands.trigger(CloseContextMenus);
    let pos = event.pos;
    debug!("open context menu at: {pos}");

    commands
        .spawn((
            Name::new("distribution selector"),
            crate::sidebar::dropdown::panel(pos),
            children![
                context_item("Normal"),
                context_item("LogNormal"),
                context_item("Beta"),
                context_item("Gamma"),
                context_item("Exponential"),
                context_item("Uniform"),
                context_item("Binomial"),
                context_item("Categorical")
            ],
        ))
        .observe(super::scroll::scroll_panel)
        .observe(on_select_distribution);
}
