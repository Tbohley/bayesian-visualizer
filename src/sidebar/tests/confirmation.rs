use super::*;
use bevy::{
    camera::NormalizedRenderTarget,
    picking::{
        backend::HitData,
        pointer::{Location, PointerButton, PointerId},
    },
    window::WindowRef,
};

fn app_with_results() -> App {
    let mut app = App::new();
    app.world_mut().spawn(Window::default());
    app.add_observer(on_request_graph_change_confirmation)
        .add_observer(on_trigger_close_menus)
        .add_observer(super::super::compute_menu::on_open_operation_menu)
        .add_observer(super::super::vector_menu::apply_vector_values)
        .add_observer(delete_selected_node);
    let mut graph = crate::bayesian_core::GraphIR::new();
    use crate::bayesian_core::{NodeIR, ParamIR};
    graph.nodes.insert(1, NodeIR::Scalar { value: 0. });
    graph.nodes.insert(2, NodeIR::Scalar { value: 1. });
    graph.nodes.insert(
        3,
        NodeIR::Random {
            dist_type: "Normal".into(),
            params: vec![ParamIR { from_node: 1 }, ParamIR { from_node: 2 }],
        },
    );
    let results = graph.compile().unwrap().run_inference(42, 2, 0).unwrap();
    app.insert_resource(InferenceResultResource(results));
    app
}

fn press(app: &mut App, target: Entity) {
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<Window>>()
        .single(app.world())
        .unwrap();
    let location = Location {
        target: NormalizedRenderTarget::Window(WindowRef::Entity(window).normalize(None).unwrap()),
        position: Vec2::ZERO,
    };
    app.world_mut().trigger(Pointer::new(
        PointerId::Mouse,
        location,
        Press {
            button: PointerButton::Primary,
            hit: HitData::new(window, 0., None, None),
            count: 1,
        },
        target,
    ));
    app.world_mut().flush();
    app.update();
}
fn answer(app: &mut App, confirm: bool) {
    let mut query = app
        .world_mut()
        .query::<(Entity, &GraphChangeConfirmationChoice)>();
    let target = query
        .iter(app.world())
        .find(|(_, c)| matches!(c, GraphChangeConfirmationChoice::Confirm) == confirm)
        .unwrap()
        .0;
    press(app, target);
}
fn choose_operation(app: &mut App, operation: Operation) {
    app.world_mut()
        .trigger(OpenOperationMenu { pos: Vec2::ZERO });
    app.world_mut().flush();
    app.update();
    let mut query = app.world_mut().query::<(Entity, &ContextMenuItem)>();
    let target = query
        .iter(app.world())
        .find(|(_, item)| item.0 == operation.name())
        .unwrap()
        .0;
    press(app, target);
}
fn compute(app: &mut App) -> Entity {
    app.world_mut()
        .spawn((
            Selected,
            ComputeNode {
                operation: Operation::Add,
                params: compute_params(&Operation::Add),
            },
        ))
        .id()
}

#[test]
fn confirming_replays_the_chosen_operation_after_its_menu_is_gone() {
    let mut app = app_with_results();
    let node = compute(&mut app);
    choose_operation(&mut app, Operation::Multiplex);
    assert_eq!(
        app.world().get::<ComputeNode>(node).unwrap().operation,
        Operation::Add
    );
    assert!(app.world().contains_resource::<InferenceResultResource>());
    assert_eq!(
        app.world_mut()
            .query_filtered::<Entity, With<ContextMenu>>()
            .iter(app.world())
            .count(),
        0
    );
    answer(&mut app, true);
    let node = app.world().get::<ComputeNode>(node).unwrap();
    assert_eq!(node.operation, Operation::Multiplex);
    assert_eq!(node.params.len(), 1);
    assert!(!app.world().contains_resource::<InferenceResultResource>());
    assert!(!app.world().contains_resource::<PendingGraphChange>());
}

#[test]
fn keeping_results_discards_the_pending_edit() {
    let mut app = app_with_results();
    let node = compute(&mut app);
    choose_operation(&mut app, Operation::Multiplex);
    answer(&mut app, false);
    assert_eq!(
        app.world().get::<ComputeNode>(node).unwrap().operation,
        Operation::Add
    );
    assert!(app.world().contains_resource::<InferenceResultResource>());
    assert!(!app.world().contains_resource::<PendingGraphChange>());
    choose_operation(&mut app, Operation::Softmax);
    answer(&mut app, true);
    assert_eq!(
        app.world().get::<ComputeNode>(node).unwrap().operation,
        Operation::Softmax
    );
}

#[test]
fn confirming_vector_edit_applies_saved_values_to_the_original_node() {
    let mut app = app_with_results();
    let node = app.world_mut().spawn(VectorNode::default()).id();
    app.world_mut()
        .trigger(super::super::vector_menu::ApplyVectorValues {
            node,
            text: "3, 8".into(),
            element: crate::bayesian_core::ScalarType::Integer,
        });
    app.world_mut().flush();
    app.update();
    assert_eq!(
        app.world().get::<VectorNode>(node).unwrap().elements.len(),
        3
    );
    answer(&mut app, true);
    assert_eq!(
        app.world().get::<VectorNode>(node).unwrap().elements,
        VectorElements::Integer(vec![3, 8])
    );
}

#[test]
fn confirming_delete_uses_the_original_selection() {
    let mut app = app_with_results();
    let original = compute(&mut app);
    app.world_mut().trigger(DeleteSelectedNode);
    app.world_mut().flush();
    app.update();
    assert!(app.world().get_entity(original).is_ok());
    app.world_mut().entity_mut(original).remove::<Selected>();
    let next = compute(&mut app);
    answer(&mut app, true);
    assert!(app.world().get_entity(original).is_err());
    assert!(app.world().get_entity(next).is_ok());
}

#[test]
fn confirming_scalar_text_edit_uses_the_submitted_value() {
    let mut app = app_with_results();
    app.init_resource::<InputFocus>()
        .init_resource::<ButtonInput<KeyCode>>();
    let node = app
        .world_mut()
        .spawn((
            Selected,
            ScalarNode {
                val: 1.,
                name: None,
            },
        ))
        .id();
    let field = app
        .world_mut()
        .spawn((
            ScalarValueTextbox,
            Name::new("scalar"),
            bevy::text::EditableText::new("7.5"),
        ))
        .id();
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(field, bevy::input_focus::FocusCause::Navigated);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Enter);
    app.world_mut()
        .run_system_cached(super::super::scalar_menu::on_enter_clicked)
        .unwrap();
    app.world_mut().flush();
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();
    *app.world_mut()
        .get_mut::<bevy::text::EditableText>(field)
        .unwrap() = bevy::text::EditableText::new("99");
    assert_eq!(app.world().get::<ScalarNode>(node).unwrap().val, 1.);
    answer(&mut app, true);
    assert_eq!(app.world().get::<ScalarNode>(node).unwrap().val, 7.5);
}

#[test]
fn confirming_plate_creation_keeps_the_completed_rectangle() {
    let mut app = app_with_results();
    app.init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<ColorMaterial>>()
        .add_observer(crate::graph::on_plate_drag_end);
    let bounds = PlateBounds::from_points(Vec2::splat(-100.), Vec2::splat(100.));
    let draft = app
        .world_mut()
        .spawn((
            PlateDraft,
            Plate {
                origin: bounds.min,
                bounds,
                data: Dataset {
                    name: "No dataset".into(),
                    n: 10,
                    data: Default::default(),
                },
                mapping: Default::default(),
            },
        ))
        .id();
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
        DragEnd {
            button: PointerButton::Primary,
            distance: Vec2::splat(200.),
        },
        draft,
    ));
    app.world_mut().flush();
    app.update();
    assert!(app.world().get_entity(draft).is_err());
    answer(&mut app, true);
    let mut query = app
        .world_mut()
        .query_filtered::<(&GraphNode, &Plate), Without<PlateDraft>>();
    let (_, plate) = query.single(app.world()).unwrap();
    assert_eq!(plate.bounds, bounds);
}
