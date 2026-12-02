use bevy::prelude::*;
mod bayesian_core;
mod bevy_to_fugue;
mod constants;
mod data_vis;
mod graph;
mod nodes;
mod sidebar;
mod ui;
use crate::data_vis::{
    HistogramBinCount, apply_typed_histogram_bin_count, close_histogram_panel,
    open_histogram_panel, open_joint_distribution_view, update_histogram_selection_controls,
};
use crate::graph::*;
use crate::nodes::*;
use crate::sidebar::*;
use crate::ui::*;
use bevy_to_fugue::compilation::compile;
use bevy_to_fugue::inference::poll_inference_job;
use bevy_to_fugue::inference::update_inference_progress;
pub use constants::*;
use sidebar::compute_menu::on_open_operation_menu;
use sidebar::global::invalidate_compilation_on_graph_change;
use sidebar::global::load_global_sidebar;
use sidebar::global::on_request_graph_change_confirmation;
use sidebar::global::set_inference_controls_enabled;
use sidebar::global::update_random_seed_placeholder;
use sidebar::link_params::on_open_param_link_menu;
use sidebar::plate_menu::{on_open_dataset_menu, on_open_plate_mapping_menu};
use sidebar::random_menu::on_open_distribution_menu;
use sidebar::scalar_menu::on_enter_clicked;

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
) {
    commands.spawn(Camera2d);

    //spawn clickable background
    commands
        .spawn((
            Canvas,
            Mesh2d(meshes.add(Rectangle::new(1., 1.))),
            MeshMaterial2d(materials.add(CANVAS_COLOR)),
            NodeMode(NodeType::Random),
            Transform::from_xyz(0., 0., -100.),
        ))
        .observe(on_background_click)
        .observe(ui::editor::on_canvas_drag_start)
        .observe(ui::editor::on_canvas_drag)
        .observe(ui::editor::on_canvas_drag_end)
        .observe(on_plate_drag_start)
        .observe(on_plate_drag)
        .observe(on_plate_drag_end);

    commands.insert_resource(Datasets {
        datasets: vec![
            Dataset::from_csv(
                "fugue_gaussian_mixture.csv",
                include_bytes!("../assets/data/fugue_gaussian_mixture.csv"),
            )
            .expect("Gaussian mixture data should be valid"),
            Dataset::from_csv(
                "SATandGPA.csv",
                include_bytes!("../assets/data/SATandGPA.csv"),
            )
            .expect("prefilled data should be valid"),
            Dataset::from_csv(
                "poly_reg.csv",
                include_bytes!("../assets/data/poly_reg.csv"),
            )
            .expect("prefilled data should be valid"),
            Dataset::from_csv(
                "sim_sleep_react.csv",
                include_bytes!("../assets/data/sim_sleep_react.csv"),
            )
            .expect("prefilled data should be valid"),
        ]
        .into_iter()
        .chain(discrete_datasets())
        .collect(),
    });
}

fn main() {
    App::new()
        .add_plugins((
            ui::editor::EditorPlugin,
            DefaultPlugins.set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Bayesian Visualizer".to_string(),
                    canvas: cfg!(target_family = "wasm")
                        .then(|| "#bayesian-visualizer".to_string()),
                    fit_canvas_to_parent: cfg!(target_family = "wasm"),
                    ..default()
                }),
                ..default()
            }),
            MeshPickingPlugin,
        ))
        .init_resource::<ReducedView>()
        .init_resource::<sidebar::task_access::TaskAccess>()
        .add_observer(sidebar::task_access::on_submit_pin)
        .add_systems(
            Update,
            (
                sidebar::task_access::on_pin_enter,
                sidebar::task_access::sync_access_controls,
            ),
        )
        .init_resource::<HistogramBinCount>()
        .add_observer(on_open_distribution_menu)
        .add_observer(on_open_dataset_menu)
        .add_observer(on_open_plate_mapping_menu)
        .add_observer(on_open_preset_menu)
        .add_observer(on_request_preset_confirmation)
        .add_observer(on_request_graph_change_confirmation)
        .add_observer(on_load_preset)
        .add_observer(on_trigger_close_menus)
        .add_observer(on_open_operation_menu)
        .add_observer(sidebar::collect_menu::edit_collect_inputs)
        .add_observer(on_open_param_link_menu)
        .add_observer(autofill_next_param)
        .add_observer(set_node_name)
        .add_observer(sidebar::scalar_menu::toggle_scalar_type)
        .add_observer(sidebar::scalar_menu::commit_scalar_value)
        .add_observer(sidebar::scalar_menu::commit_scalar_on_click_away)
        .add_observer(sidebar::vector_menu::apply_vector_values)
        .add_observer(toggle_reduced_view)
        .add_observer(throw_err)
        .add_observer(show_compilation_error_markers)
        .add_observer(clear_toasts)
        .add_observer(compile)
        .add_observer(bevy_to_fugue::inference::delete_inference_results)
        .add_observer(bevy_to_fugue::inference::restart_inference)
        .add_observer(bevy_to_fugue::inference::process_inference_request)
        .add_observer(set_inference_controls_enabled)
        .add_observer(delete_selected_node)
        .add_observer(reload_sidebar)
        .add_observer(open_histogram_panel)
        .add_observer(open_joint_distribution_view)
        .add_observer(close_histogram_panel)
        .add_systems(Update, sidebar::collect_menu::animate_drag)
        .add_systems(
            Update,
            data_vis::categorical::poll_category_selections
                .before(update_histogram_selection_controls),
        )
        .add_systems(
            Update,
            data_vis::joint_data::poll_joint_selections.before(update_histogram_selection_controls),
        )
        .add_systems(
            Update,
            nodes::multiplex::sync_multiplex_inputs.before(invalidate_compilation_on_graph_change),
        )
        .add_systems(Startup, (setup, load_global_sidebar))
        .add_systems(
            Update,
            (
                sidebar::dropdown::style_items,
                on_enter_clicked,
                sidebar::vector_menu::on_vector_enter,
                delete_selected_node_on_backspace,
                refresh_links_for_resized_random_nodes,
                refresh_reduced_view,
                apply_typed_histogram_bin_count,
                update_histogram_selection_controls,
                poll_inference_job,
                update_inference_progress,
                invalidate_compilation_on_graph_change,
                relabel_plates,
                update_plate_handle_colors,
                update_random_seed_placeholder,
                tick_error_toasts,
                tick_compilation_error_markers,
                click_error_toasts,
                update_node_observation_colors,
            ),
        )
        .run();
}
