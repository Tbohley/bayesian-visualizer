use super::*;
use crate::{data_vis::*, sidebar::*, ui::editor::*};
use bevy::{
    camera::NormalizedRenderTarget,
    input::mouse::MouseWheel,
    input_focus::InputFocus,
    picking::{
        backend::HitData,
        pointer::{Location, PointerButton, PointerId},
    },
    window::WindowRef,
};
use std::time::{Duration, Instant};

#[test]
fn streamed_draws_extend_class_selections_for_each_data_point() {
    use std::collections::HashSet;
    let mut result = InferenceResult {
        seed: 1,
        n_samples: 1,
        n_warmup: 0,
        samples_by_node: HashMap::from([(4, vec![Arc::from(vec![0., 1., 1.])])]),
        node_extents: HashMap::from([(4, vec![3])]),
        node_shapes: HashMap::new(),
        traces: vec![],
    };
    let mut selections = SampleSelections {
        entries: vec![SampleSelection {
            source: SelectionSource::Histogram {
                node_id: 4,
                lower: -0.5,
                upper: 0.5,
            },
            context_plate_ids: vec![9],
            context_instance_paths: vec![vec![0], vec![1], vec![2]],
            draws_by_instance: HashMap::from([(vec![0], HashSet::from([0]))]),
        }],
    };
    selections.entries.push(SampleSelection {
        source: SelectionSource::Category {
            node_id: 4,
            class: 0,
            data: crate::data_vis::categorical::CategoryData {
                classes: 2,
                counts: vec![1, 0, 0, 1, 0, 1],
                draws: result.samples_by_node[&4].clone(),
                extents: vec![3],
            },
        },
        context_plate_ids: vec![9],
        context_instance_paths: vec![vec![0], vec![1], vec![2]],
        draws_by_instance: HashMap::new(),
    });
    append_live_draws(
        &mut result,
        vec![
            HashMap::from([(4, Arc::from(vec![1., 0., 1.]))]),
            HashMap::from([(4, Arc::from(vec![0., 0., 1.]))]),
        ],
        Some(&mut selections),
    );
    assert_eq!(result.n_samples, 3);
    let SelectionSource::Category { data, .. } = &selections.entries[1].source else {
        panic!("expected cached category");
    };
    assert_eq!(data.counts, vec![2, 1, 2, 1, 0, 3]);
    assert_eq!(data.draws.len(), 3);
    assert!(selections.entries[1].draws_by_instance.is_empty());
    assert_eq!(
        selections.entries[0].draws_by_instance[&vec![0]],
        HashSet::from([0, 2])
    );
    assert_eq!(
        selections.entries[0].draws_by_instance[&vec![1]],
        HashSet::from([1, 2])
    );
    assert!(
        !selections.entries[0]
            .draws_by_instance
            .contains_key(&vec![2])
    );
}

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::asset::AssetPlugin::default(),
        EditorPlugin,
    ))
    .init_resource::<Assets<Mesh>>()
    .init_resource::<Assets<ColorMaterial>>()
    .init_asset::<Image>()
    .init_resource::<ReducedView>()
    .init_resource::<HistogramBinCount>()
    .init_resource::<InputFocus>()
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<ButtonInput<MouseButton>>()
    .add_message::<MouseWheel>()
    .add_systems(Startup, global::load_global_sidebar)
    .add_systems(
        Update,
        (poll_inference_job, update_inference_progress).chain(),
    )
    .add_observer(open_histogram_panel)
    .add_observer(close_histogram_panel)
    .add_observer(delete_inference_results)
    .add_observer(restart_inference)
    .add_observer(process_inference_request)
    .add_observer(global::set_inference_controls_enabled);
    app.world_mut().spawn(Window::default());
    app.world_mut().spawn(Camera2d);
    app.world_mut()
        .spawn((Canvas, NodeMode(NodeType::Random), Transform::default()));
    let mut graph = GraphIR::new();
    graph.nodes.insert(1, NodeIR::Scalar { value: 0. });
    graph.nodes.insert(2, NodeIR::Scalar { value: 1. });
    graph.nodes.insert(
        3,
        NodeIR::Random {
            dist_type: "Normal".into(),
            params: vec![ParamIR { from_node: 1 }, ParamIR { from_node: 2 }],
        },
    );
    app.insert_resource(GraphIRResource(graph.compile().unwrap()));
    app.world_mut().spawn((
        GraphNode(3),
        Transform::default(),
        RandomNode {
            name: Some("theta".into()),
            dist_type: "Normal".into(),
            params: vec![],
        },
    ));
    app.update();
    app.update();
    for (name, value) in [
        ("number_of_samples_textbox", "20"),
        ("number_of_rounds_textbox", "5"),
        ("random_seed_textbox", "42"),
    ] {
        let mut query = app.world_mut().query::<(&Name, &mut EditableText)>();
        for (n, mut text) in query.iter_mut(app.world_mut()) {
            if n.as_str() == name {
                *text = EditableText::new(value);
            }
        }
    }
    app
}

fn click(app: &mut App, name: &str) {
    let mut query = app.world_mut().query::<(Entity, &Name)>();
    let target = query
        .iter(app.world())
        .find(|(_, n)| n.as_str() == name)
        .unwrap()
        .0;
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<Window>>()
        .single(app.world())
        .unwrap();
    app.world_mut().trigger(Pointer::new(
        PointerId::Mouse,
        Location {
            target: NormalizedRenderTarget::Window(
                WindowRef::Entity(window).normalize(None).unwrap(),
            ),
            position: Vec2::ZERO,
        },
        Click {
            button: PointerButton::Primary,
            hit: HitData::new(window, 0., None, None),
            duration: Duration::from_millis(50),
            count: 1,
        },
        target,
    ));
    app.world_mut().flush();
}
fn pump(app: &mut App, until: impl Fn(&World) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        app.update();
        if until(app.world()) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "inference worker did not reach the expected state"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn paused_and_drained(world: &World) -> bool {
    let job = world.resource::<InferenceJob>();
    job.control.paused.load(Ordering::Relaxed)
        && world
            .get_resource::<InferenceResultResource>()
            .is_some_and(|r| r.0.n_samples == job.control.samples_completed.load(Ordering::Relaxed))
}

#[test]
fn session_continues_indefinitely_pauses_deletes_and_does_not_reopen_closed_histograms() {
    let mut app = app();
    click(&mut app, "run_inference_button");
    // Enter analysis immediately, before the first result is polled from the worker.
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Analysis);
    assert!(!app.world().contains_resource::<InferenceResultResource>());
    pump(&mut app, paused_and_drained);
    assert_eq!(
        app.world()
            .resource::<InferenceResultResource>()
            .0
            .n_samples,
        20
    );
    let mut setup = app
        .world_mut()
        .query_filtered::<&Node, With<InferenceSetup>>();
    assert_eq!(setup.single(app.world()).unwrap().display, Display::None);
    let mut session = app
        .world_mut()
        .query_filtered::<&Node, With<InferenceSessionPanel>>();
    assert_eq!(session.single(app.world()).unwrap().display, Display::Flex);
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Analysis);
    assert_eq!(
        app.world_mut()
            .query::<&HistogramView>()
            .iter(app.world())
            .count(),
        1
    );
    let control = app.world().resource::<InferenceJob>().control.clone();
    assert!(control.proposed.load(Ordering::Relaxed) > 0);
    assert!(control.accepted.load(Ordering::Relaxed) <= control.proposed.load(Ordering::Relaxed));
    app.world_mut().trigger(CloseHistogramPanel);
    app.world_mut().flush();
    click(&mut app, "continue_sampling_button");
    assert_eq!(
        app.world().resource::<InferenceJob>().requested_samples,
        usize::MAX
    );
    pump(&mut app, |w| {
        w.resource::<InferenceJob>()
            .control
            .samples_completed
            .load(Ordering::Relaxed)
            > 60
    });
    click(&mut app, "continue_sampling_button");
    pump(&mut app, paused_and_drained);
    let count = app
        .world()
        .resource::<InferenceResultResource>()
        .0
        .n_samples;
    assert!(count > 60);
    assert_eq!(control.warmup_completed.load(Ordering::Relaxed), 5);
    assert_eq!(
        app.world_mut()
            .query::<&HistogramView>()
            .iter(app.world())
            .count(),
        0
    );
    for _ in 0..5 {
        app.update();
    }
    assert_eq!(
        app.world()
            .resource::<InferenceResultResource>()
            .0
            .n_samples,
        count
    );
    app.world_mut().trigger(DeleteInferenceResults);
    app.world_mut().flush();
    app.update();
    assert!(control.cancel_requested.load(Ordering::Relaxed));
    assert!(!app.world().contains_resource::<InferenceJob>());
    assert!(!app.world().contains_resource::<InferenceResultResource>());
    assert!(!app.world().contains_resource::<InferenceStatusResource>());
    assert!(app.world().contains_resource::<GraphIRResource>());
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Editing);
    assert_eq!(setup.single(app.world()).unwrap().display, Display::Flex);
    assert_eq!(session.single(app.world()).unwrap().display, Display::None);
    let samples = app
        .world_mut()
        .query_filtered::<&EditableText, With<NumberOfSamplesTextbox>>()
        .single(app.world())
        .unwrap();
    assert_eq!(samples.value(), "20");
}

#[test]
fn entering_edit_mode_before_any_draws_arrive_stops_the_inference_job() {
    let mut app = app();
    app.add_observer(crate::sidebar::confirmation::on_request_graph_change_confirmation);
    click(&mut app, "run_inference_button");
    assert!(!app.world().contains_resource::<InferenceResultResource>());
    let control = app.world().resource::<InferenceJob>().control.clone();
    app.world_mut().trigger(EditModel::Pencil);
    app.world_mut().flush();
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Analysis);
    assert!(!control.cancel_requested.load(Ordering::Relaxed));
    let confirm = app
        .world_mut()
        .query::<(Entity, &Name)>()
        .iter(app.world())
        .find(|(_, name)| name.as_str() == "Enter edit mode")
        .unwrap()
        .0;
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<Window>>()
        .single(app.world())
        .unwrap();
    app.world_mut().trigger(Pointer::new(
        PointerId::Mouse,
        Location {
            target: NormalizedRenderTarget::Window(
                WindowRef::Entity(window).normalize(None).unwrap(),
            ),
            position: Vec2::ZERO,
        },
        Press {
            button: PointerButton::Primary,
            hit: HitData::new(window, 0., None, None),
            count: 1,
        },
        confirm,
    ));
    app.world_mut().flush();
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Editing);
    assert!(control.cancel_requested.load(Ordering::Relaxed));
    assert!(control.discard_result.load(Ordering::Relaxed));
    assert!(!app.world().contains_resource::<InferenceJob>());
    assert!(!app.world().contains_resource::<InferenceStatusResource>());
}

#[test]
fn restart_clears_the_run_and_restores_setup_without_losing_seed_and_round_entries() {
    let mut app = app();
    click(&mut app, "run_inference_button");
    pump(&mut app, paused_and_drained);
    let old = app.world().resource::<InferenceJob>().control.clone();
    click(&mut app, "restart_inference_button");
    app.update();
    assert!(old.cancel_requested.load(Ordering::Relaxed));
    assert!(old.discard_result.load(Ordering::Relaxed));
    assert!(!app.world().contains_resource::<InferenceJob>());
    assert!(!app.world().contains_resource::<InferenceResultResource>());
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Editing);
    let setup = app
        .world_mut()
        .query_filtered::<&Node, With<InferenceSetup>>()
        .single(app.world())
        .unwrap();
    assert_eq!(setup.display, Display::Flex);
    for (name, expected) in [
        ("random_seed_textbox", "42"),
        ("number_of_rounds_textbox", "5"),
        ("number_of_samples_textbox", "20"),
    ] {
        let mut fields = app.world_mut().query::<(&Name, &EditableText)>();
        assert_eq!(
            fields
                .iter(app.world())
                .find(|(field, _)| field.as_str() == name)
                .unwrap()
                .1
                .value(),
            expected
        );
    }
    click(&mut app, "run_inference_button");
    pump(&mut app, paused_and_drained);
    assert_eq!(
        app.world()
            .resource::<InferenceResultResource>()
            .0
            .n_samples,
        20
    );
    app.world_mut().trigger(DeleteInferenceResults);
    app.world_mut().flush();
}
