use super::*;
use crate::graph::{OpenPresetMenu, Plate};

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<ColorMaterial>>()
        .init_resource::<InputFocus>()
        .init_resource::<TaskAccess>()
        .insert_resource(Datasets {
            datasets: crate::graph::discrete_datasets(),
        })
        .add_observer(on_submit_pin)
        .add_observer(crate::graph::on_load_preset)
        .add_observer(crate::graph::on_request_preset_confirmation)
        .add_observer(crate::graph::on_open_preset_menu)
        .add_observer(crate::sidebar::plate_menu::on_open_dataset_menu);
    app.world_mut().spawn((TaskPinInput, EditableText::new("")));
    app
}

fn submit(app: &mut App, pin: &str) {
    let world = app.world_mut();
    let mut inputs = world.query_filtered::<&mut EditableText, With<TaskPinInput>>();
    *inputs.single_mut(world).unwrap() = EditableText::new(pin);
    world.trigger(SubmitTaskPin);
    world.flush();
}

fn dataset_options(app: &mut App) -> Vec<String> {
    app.world_mut().trigger(OpenDatasetMenu { pos: Vec2::ZERO });
    app.world_mut().flush();
    let world = app.world_mut();
    let mut query = world.query::<&ContextMenuItem>();
    let mut names = query
        .iter(world)
        .map(|item| item.0.clone())
        .collect::<Vec<_>>();
    names.sort();
    names
}

#[test]
fn pins_are_numeric_and_only_known_pins_change_access() {
    for pin in [
        COIN_TUTORIAL_PIN,
        LOGISTIC_CONSTRUCTION_PIN,
        MIXTURE_DEBUGGING_PIN,
        FULL_ACCESS_PIN,
    ] {
        assert!((5..=8).contains(&pin.len()));
        assert!(pin.bytes().all(|byte| byte.is_ascii_digit()));
    }
    assert_eq!(
        TaskAccess::from_pin(" 101010 \n"),
        Some(TaskAccess::CoinTutorial)
    );
    for pin in [
        "", "12345", "10101a", "0101010", "31415900", "100101", "200201",
    ] {
        assert_eq!(TaskAccess::from_pin(pin), None);
    }
    let mut app = app();
    submit(&mut app, "123456");
    assert_eq!(*app.world().resource::<TaskAccess>(), TaskAccess::Locked);
    submit(&mut app, FULL_ACCESS_PIN);
    submit(&mut app, "bad pin");
    assert_eq!(*app.world().resource::<TaskAccess>(), TaskAccess::Full);
}

#[test]
fn locked_session_hides_datasets_and_preset_menu() {
    let mut app = app();
    assert_eq!(dataset_options(&mut app), vec!["No dataset"]);
    app.world_mut().trigger(OpenPresetMenu { pos: Vec2::ZERO });
    app.world_mut().flush();
    let world = app.world_mut();
    let mut names = world.query::<&Name>();
    assert!(
        !names
            .iter(world)
            .any(|name| name.as_str() == "preset selector")
    );
}

#[test]
fn tutorial_loads_a_complete_model_and_backdoor_restores_access_without_resetting_it() {
    let mut app = app();
    submit(&mut app, COIN_TUTORIAL_PIN);
    assert_eq!(
        *app.world().resource::<TaskAccess>(),
        TaskAccess::CoinTutorial
    );
    assert_eq!(
        dataset_options(&mut app),
        vec!["No dataset", "coin_flips.csv"]
    );
    let world = app.world_mut();
    let mut plates = world.query::<(Entity, &Plate)>();
    let (plate_entity, plate) = plates.single(world).unwrap();
    assert_eq!(plate.data.name, "coin_flips.csv");
    assert_eq!(plate.mapping.len(), 1);
    let (&observed_node, column) = plate.mapping.iter().next().unwrap();
    assert_eq!(column, "flip");
    assert_eq!(
        world.get::<RandomNode>(observed_node).unwrap().dist_type,
        "Binomial"
    );
    let mut random_nodes = world.query::<&RandomNode>();
    let mut names = random_nodes
        .iter(world)
        .map(|node| node.name.as_deref().unwrap())
        .collect::<Vec<_>>();
    names.sort();
    assert_eq!(names, vec!["n", "p"]);

    // The model reached through the PIN must be ready for inference.
    app.add_observer(crate::bevy_to_fugue::compilation::compile);
    app.world_mut()
        .trigger(crate::bevy_to_fugue::TriggerCompilation);
    app.world_mut().flush();
    let compiled = &app
        .world()
        .resource::<crate::bevy_to_fugue::GraphIRResource>()
        .0;
    let result = compiled.run_inference(42, 100, 100).unwrap();
    assert_eq!(result.n_samples, 100);
    let world = app.world_mut();

    // A queued or stale menu choice cannot attach another task's data.
    world
        .commands()
        .queue(super::super::pending_edit::SidebarEdit::Dataset(
            plate_entity,
            "sensor_faults.csv".into(),
        ));
    world.flush();
    assert_eq!(
        world.get::<Plate>(plate_entity).unwrap().data.name,
        "coin_flips.csv"
    );

    submit(&mut app, FULL_ACCESS_PIN);
    assert_eq!(*app.world().resource::<TaskAccess>(), TaskAccess::Full);
    assert!(app.world().get::<Plate>(plate_entity).is_some());
    // Remove earlier menus so we inspect only the new dropdown.
    let world = app.world_mut();
    let menus = world
        .query_filtered::<Entity, With<ContextMenu>>()
        .iter(world)
        .collect::<Vec<_>>();
    for menu in menus {
        world.despawn(menu);
    }
    assert_eq!(
        dataset_options(&mut app),
        vec![
            "No dataset",
            "coin_flips.csv",
            "component_failures.csv",
            "parcel_weights.csv",
            "sensor_faults.csv"
        ]
    );
    app.world_mut().trigger(OpenPresetMenu { pos: Vec2::ZERO });
    app.world_mut().flush();
    let world = app.world_mut();
    let mut names = world.query::<&Name>();
    assert!(
        names
            .iter(world)
            .any(|name| name.as_str() == "preset selector")
    );
}

#[test]
fn changing_to_tutorial_waits_for_confirmation_and_updates_button_visibility() {
    let mut app = app();
    let button = app
        .world_mut()
        .spawn((PresetAccessButton, Node::default()))
        .id();
    app.add_systems(Update, sync_access_controls);
    app.update();
    assert_eq!(
        app.world().get::<Node>(button).unwrap().display,
        Display::None
    );
    submit(&mut app, FULL_ACCESS_PIN);
    app.update();
    assert_eq!(
        app.world().get::<Node>(button).unwrap().display,
        Display::Flex
    );
    let node = app.world_mut().spawn(GraphNode(123)).id();
    submit(&mut app, COIN_TUTORIAL_PIN);
    assert_eq!(*app.world().resource::<TaskAccess>(), TaskAccess::Full);
    assert!(app.world().get_entity(node).is_ok());
    assert!(
        app.world_mut()
            .query::<&Name>()
            .iter(app.world())
            .any(|name| name.as_str() == "preset confirmation")
    );
    // The confirmation's Load action sends this same event.
    app.world_mut().trigger(LoadPreset::coin_tutorial());
    app.world_mut().flush();
    app.update();
    assert_eq!(
        *app.world().resource::<TaskAccess>(),
        TaskAccess::CoinTutorial
    );
    assert_eq!(
        app.world().get::<Node>(button).unwrap().display,
        Display::None
    );
    assert!(app.world().get_entity(node).is_err());
    assert!(
        !app.world()
            .resource::<crate::ui::history::History>()
            .can_undo()
    );
}

#[test]
fn construction_pin_loads_data_and_predictor_without_a_completed_model() {
    let mut app = app();
    submit(&mut app, LOGISTIC_CONSTRUCTION_PIN);
    assert_eq!(
        *app.world().resource::<TaskAccess>(),
        TaskAccess::LogisticConstruction
    );
    assert_eq!(
        dataset_options(&mut app),
        vec!["No dataset", "component_failures.csv"]
    );
    let world = app.world_mut();
    let mut plates = world.query::<&Plate>();
    let plate = plates.single(world).unwrap();
    assert_eq!(plate.data.n, 60);
    assert_eq!(plate.mapping.len(), 1);
    let (&predictor, column) = plate.mapping.iter().next().unwrap();
    assert_eq!(column, "temperature_c");
    assert_eq!(
        world.get::<ScalarNode>(predictor).unwrap().name.as_deref(),
        Some("temp")
    );
    assert!(
        plate.data.data["failed"]
            .iter()
            .all(|&y| y == 0. || y == 1.)
    );
    assert_eq!(world.query::<&RandomNode>().iter(world).count(), 0);
    assert_eq!(world.query::<&ComputeNode>().iter(world).count(), 0);
}

#[test]
fn debugging_pin_loads_complete_mixture_and_only_its_dataset() {
    let mut app = app();
    submit(&mut app, MIXTURE_DEBUGGING_PIN);
    assert_eq!(
        *app.world().resource::<TaskAccess>(),
        TaskAccess::MixtureDebugging
    );
    assert_eq!(
        dataset_options(&mut app),
        vec!["No dataset", "parcel_weights.csv"]
    );
    let world = app.world_mut();
    let mut plates = world.query::<&Plate>();
    let plate = plates.single(world).unwrap();
    assert_eq!(plate.data.n, 320);
    assert_eq!(
        plate
            .mapping
            .values()
            .filter(|column| column.as_str() == "weight_kg")
            .count(),
        1
    );
    let mut nodes = world.query::<&RandomNode>();
    assert_eq!(
        nodes
            .iter(world)
            .filter(|node| node
                .name
                .as_deref()
                .is_some_and(|name| name.starts_with("mu")))
            .count(),
        3
    );
    assert!(
        !nodes
            .iter(world)
            .any(|node| matches!(node.name.as_deref(), Some("new_type" | "new_weight")))
    );
    assert!(!TaskAccess::MixtureDebugging.allows_dataset("component_failures.csv"));
}

#[test]
fn loaded_debugging_model_is_framed_between_sidebars_and_above_results() {
    let mut app = app();
    let window_size = Vec2::new(1280., 800.);
    app.world_mut().spawn(Window {
        resolution: (1280, 800).into(),
        ..default()
    });
    let camera = app
        .world_mut()
        .spawn((Camera2d, Transform::from_xyz(3000., -2000., 0.)))
        .id();
    submit(&mut app, MIXTURE_DEBUGGING_PIN);
    let transform = *app.world().get::<Transform>(camera).unwrap();
    let Projection::Orthographic(projection) = app.world().get::<Projection>(camera).unwrap()
    else {
        panic!("expected an orthographic camera");
    };
    let scale = projection.scale;
    let world = app.world_mut();
    let mut nodes = world.query::<(&Transform, Option<&RandomNode>, Option<&Plate>, &GraphNode)>();
    for (node_transform, random, plate, id) in nodes.iter(world) {
        let (min, max) = if let Some(plate) = plate {
            (plate.bounds.min, plate.bounds.max)
        } else {
            let width = random.map_or(25., |node| {
                RANDOM_NODE_RAD + random_node_straight_length(&random_node_label(node, id.0)) / 2.
            });
            let extent = Vec2::new(width, 25.);
            let position = node_transform.translation.truncate();
            (position - extent, position + extent)
        };
        for point in [min, max] {
            let relative = (point - transform.translation.truncate()) / scale;
            let screen = window_size / 2. + Vec2::new(relative.x, -relative.y);
            assert!(
                screen.x >= 340. && screen.x <= 940.,
                "node {} horizontal clipping: {screen:?}",
                id.0
            );
            assert!(
                screen.y >= 40. && screen.y <= 500.,
                "node {} vertical clipping: {screen:?}",
                id.0
            );
        }
    }
}
