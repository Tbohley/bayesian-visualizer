use super::*;
#[test]
fn inference_hides_toolbar_and_pencil_restores_editing_without_panels() {
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    let mut app = test_app();
    app.add_observer(crate::data_vis::close_histogram_panel);
    let toolbar = app
        .world_mut()
        .query_filtered::<Entity, With<Toolbar>>()
        .single(app.world())
        .unwrap();
    let pencil = button(&mut app, Action::Edit);
    let selected = app
        .world_mut()
        .spawn((
            GraphNode(1),
            Selected,
            Transform::from_xyz(0., 0., 1.),
            ScalarNode {
                val: 1.,
                name: None,
            },
        ))
        .id();
    app.world_mut()
        .spawn((crate::sidebar::LocalSidebar, Node::default()));
    app.world_mut()
        .spawn((crate::data_vis::InferenceHistogramPanel, Node::default()));
    app.world_mut().trigger(InspectModel);
    app.update();
    assert_eq!(
        app.world().get::<Node>(toolbar).unwrap().display,
        Display::None
    );
    assert_eq!(
        app.world().get::<Node>(pencil).unwrap().display,
        Display::Flex
    );
    pointer(
        &mut app,
        pencil,
        Vec2::new(SIDEBAR_WIDTH + 20., 20.),
        Click {
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
            duration: std::time::Duration::from_millis(50),
            count: 1,
        },
    );
    app.update();
    assert!(!app.world().resource::<EditorMode>().is_analysis());
    assert_eq!(
        app.world().get::<Node>(toolbar).unwrap().display,
        Display::Flex
    );
    assert_eq!(
        app.world().get::<Node>(pencil).unwrap().display,
        Display::Flex
    );
    assert!(app.world().get::<ScalarNode>(selected).is_some());
    assert!(app.world().get::<Selected>(selected).is_none());
    let mut panels = app.world_mut().query_filtered::<Entity, Or<(
        With<crate::sidebar::LocalSidebar>,
        With<crate::data_vis::InferenceHistogramPanel>,
    )>>();
    assert_eq!(panels.iter(app.world()).count(), 0);
}

#[test]
fn automatic_node_inspection_selects_node_and_opens_matching_sidebar() {
    #[derive(Resource, Default)]
    struct OpenedHistogram(Option<crate::data_vis::HistogramSubject>);
    let mut app = test_app();
    app.init_resource::<OpenedHistogram>()
        .add_observer(crate::sidebar::reload_sidebar)
        .add_observer(
            |event: On<crate::data_vis::OpenHistogramPanel>,
             mut opened: ResMut<OpenedHistogram>| {
                opened.0 = Some(event.subject);
            },
        );
    let node = app
        .world_mut()
        .spawn((
            GraphNode(7),
            Transform::from_xyz(0., 0., 1.),
            RandomNode {
                name: Some("theta".into()),
                dist_type: "Normal".into(),
                params: vec![ParamValue("mean", None), ParamValue("std_dev", None)],
            },
        ))
        .id();
    app.world_mut()
        .trigger(crate::nodes::OpenNodeInspection { node_id: 7 });
    app.world_mut().flush();
    assert!(app.world().get::<Selected>(node).is_some());
    let mut sidebars = app
        .world_mut()
        .query_filtered::<Entity, With<crate::sidebar::LocalSidebar>>();
    assert_eq!(sidebars.iter(app.world()).count(), 1);
    assert_eq!(
        app.world().resource::<OpenedHistogram>().0,
        Some(crate::data_vis::HistogramSubject::Node(7))
    );
}

#[test]
fn zoom_keeps_the_pointer_world_position_fixed_even_at_limits() {
    let mut projection = Projection::Orthographic(OrthographicProjection::default_2d());
    let mut t = Transform::from_xyz(120., -35., 0.);
    let viewport = Vec2::new(1200., 800.);
    let pointer = Vec2::new(930., 250.);
    let offset = Vec2::new(pointer.x - viewport.x / 2., viewport.y / 2. - pointer.y);
    let anchor = t.translation.truncate() + offset * camera_scale(&projection);
    for factor in [0.5, 1000., 0.00001, 1.2] {
        apply_zoom(&mut projection, &mut t, viewport, pointer, factor);
        let new_anchor = t.translation.truncate() + offset * camera_scale(&projection);
        assert!(new_anchor.distance(anchor) < 0.001);
        assert!((0.1..=8.).contains(&camera_scale(&projection)));
    }
}
#[test]
fn editor_systems_initialize_and_run_without_query_conflicts() {
    let mut app = test_app();
    assert_eq!(app.world().resource::<Editor>().tool, Tool::Select);
    let mut toolbar = app.world_mut().query_filtered::<&Node, With<Toolbar>>();
    assert_eq!(toolbar.iter(app.world()).count(), 1);
}
fn test_app() -> App {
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
    .init_resource::<ButtonInput<KeyCode>>()
    .init_resource::<ButtonInput<MouseButton>>()
    .init_resource::<InputFocus>()
    .add_message::<MouseWheel>();
    app.world_mut().spawn(Window::default());
    app.world_mut().spawn(Camera2d);
    app.world_mut()
        .spawn((Canvas, NodeMode(NodeType::Random), Transform::default()));
    app.add_observer(crate::sidebar::on_trigger_close_menus);
    app.update();
    app.update();
    app
}
fn pointer<E: std::fmt::Debug + Clone + bevy::reflect::Reflect>(
    app: &mut App,
    entity: Entity,
    position: Vec2,
    event: E,
) {
    use bevy::{
        camera::NormalizedRenderTarget,
        picking::pointer::{Location, PointerId},
        window::WindowRef,
    };
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<Window>>()
        .single(app.world())
        .unwrap();
    let location = Location {
        target: NormalizedRenderTarget::Window(WindowRef::Entity(window).normalize(None).unwrap()),
        position,
    };
    app.world_mut()
        .trigger(Pointer::new(PointerId::Mouse, location, event, entity));
    app.world_mut().flush();
}
fn button(app: &mut App, action: Action) -> Entity {
    let mut q = app.world_mut().query::<(Entity, &ToolButton)>();
    q.iter(app.world())
        .find(|(_, b)| b.action == action)
        .unwrap()
        .0
}
#[test]
fn type_picker_dismisses_hint_and_updates_the_creation_type() {
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    let mut app = test_app();
    let picker = button(&mut app, Action::NodeType);
    *app.world_mut().get_mut::<Interaction>(picker).unwrap() = Interaction::Hovered;
    app.update();
    let mut visibility = app
        .world_mut()
        .query_filtered::<&Visibility, With<ToolbarTip>>();
    assert_eq!(
        *visibility.single(app.world()).unwrap(),
        Visibility::Visible
    );
    let hit = HitData::new(Entity::PLACEHOLDER, 0., None, None);
    pointer(
        &mut app,
        picker,
        Vec2::new(600., 600.),
        Press {
            button: PointerButton::Primary,
            hit: hit.clone(),
            count: 1,
        },
    );
    app.update();
    assert_eq!(*visibility.single(app.world()).unwrap(), Visibility::Hidden);
    app.world_mut().trigger(crate::sidebar::OpenNodeTypeMenu {
        pos: Vec2::new(600., 400.),
    });
    app.world_mut().flush();
    app.update();
    let mut options = app.world_mut().query::<(Entity, &NodeTypeOption)>();
    assert_eq!(options.iter(app.world()).count(), 4);
    let constant = options
        .iter(app.world())
        .find(|(_, o)| o.0 == NodeType::Scalar)
        .unwrap()
        .0;
    pointer(
        &mut app,
        constant,
        Vec2::new(600., 450.),
        Click {
            button: PointerButton::Primary,
            hit,
            duration: std::time::Duration::from_millis(50),
            count: 1,
        },
    );
    let mut mode = app.world_mut().query::<&NodeMode>();
    assert_eq!(mode.single(app.world()).unwrap().0, NodeType::Scalar);
    let mut menus = app
        .world_mut()
        .query_filtered::<Entity, With<NodeTypeMenu>>();
    assert_eq!(menus.iter(app.world()).count(), 0);
}
#[test]
fn dragging_creates_one_default_node_and_escape_cancels_the_next_drag() {
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    let mut app = test_app();
    let mut modes = app.world_mut().query::<&mut NodeMode>();
    modes.single_mut(app.world_mut()).unwrap().0 = NodeType::Scalar;
    let adder = button(&mut app, Action::Tool(Tool::Node));
    let camera = app
        .world_mut()
        .query_filtered::<Entity, With<Camera2d>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .get_mut::<Camera>(camera)
        .unwrap()
        .computed
        .target_info = Some(bevy::camera::RenderTargetInfo {
        physical_size: UVec2::new(1280, 720),
        scale_factor: 1.,
    });
    app.world_mut()
        .get_mut::<Camera>(camera)
        .unwrap()
        .computed
        .clip_from_view = Mat4::IDENTITY;
    let start = || DragStart {
        button: PointerButton::Primary,
        hit: HitData::new(camera, 0., None, None),
    };
    let end = || DragEnd {
        button: PointerButton::Primary,
        distance: Vec2::new(200., -200.),
    };
    pointer(&mut app, adder, Vec2::new(600., 650.), start());
    assert_eq!(
        app.world().resource::<NodeDrag>().active,
        Some(NodeType::Scalar)
    );
    pointer(&mut app, adder, Vec2::new(800., 400.), end());
    let mut scalars = app.world_mut().query::<&ScalarNode>();
    assert_eq!(scalars.iter(app.world()).count(), 1);
    assert_eq!(scalars.single(app.world()).unwrap().val, 1.);
    pointer(&mut app, adder, Vec2::new(600., 650.), start());
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    assert_eq!(app.world().resource::<NodeDrag>().active, None);
    pointer(&mut app, adder, Vec2::new(800., 400.), end());
    assert_eq!(scalars.iter(app.world()).count(), 1);
    assert!(!valid_drop(
        Vec2::new(800., 400.),
        Vec2::new(1280., 720.),
        true
    ));
    assert!(!valid_drop(
        Vec2::new(1300., 400.),
        Vec2::new(1280., 720.),
        false
    ));
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();
    modes.single_mut(app.world_mut()).unwrap().0 = NodeType::Vector;
    pointer(&mut app, adder, Vec2::new(600., 650.), start());
    pointer(&mut app, adder, Vec2::new(800., 400.), end());
    let mut vectors = app.world_mut().query::<&VectorNode>();
    assert_eq!(vectors.single(app.world()).unwrap(), &VectorNode::default());
}
#[test]
fn outside_presses_close_the_type_picker_on_canvas_and_toolbar() {
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    let mut app = test_app();
    let canvas = app
        .world_mut()
        .query_filtered::<Entity, With<Canvas>>()
        .single(app.world())
        .unwrap();
    let zoom = button(&mut app, Action::ZoomIn);
    let widget = app.world_mut().spawn(Node::default()).id();
    for target in [canvas, zoom, widget] {
        app.world_mut().trigger(crate::sidebar::OpenNodeTypeMenu {
            pos: Vec2::new(600., 400.),
        });
        app.world_mut().flush();
        let mut menus = app
            .world_mut()
            .query_filtered::<Entity, With<NodeTypeMenu>>();
        assert_eq!(menus.iter(app.world()).count(), 1);
        let option = app
            .world_mut()
            .query_filtered::<Entity, With<NodeTypeOption>>()
            .iter(app.world())
            .next()
            .unwrap();
        pointer(
            &mut app,
            option,
            Vec2::new(620., 420.),
            Press {
                button: PointerButton::Primary,
                hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
                count: 1,
            },
        );
        assert_eq!(
            menus.iter(app.world()).count(),
            1,
            "pressing inside should keep the menu open"
        );
        pointer(
            &mut app,
            target,
            Vec2::new(900., 300.),
            Press {
                button: PointerButton::Primary,
                hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
                count: 1,
            },
        );
        assert_eq!(
            menus.iter(app.world()).count(),
            0,
            "outside press should dismiss the menu"
        );
    }
}

#[test]
fn toolbar_docks_above_panels_and_dragging_stays_within_canvas() {
    let mut app = test_app();
    let palette = app
        .world_mut()
        .query_filtered::<Entity, With<Toolbar>>()
        .single(app.world())
        .unwrap();
    let window = app
        .world_mut()
        .query_filtered::<&Window, ()>()
        .single(app.world())
        .unwrap();
    let size = Vec2::new(window.width(), window.height());
    assert!(matches!(app.world().get::<Node>(palette).unwrap().top,Val::Px(y) if y>12.));
    app.world_mut().resource_mut::<PalettePosition>().offset = Vec2::splat(50.);
    let sidebar = app
        .world_mut()
        .spawn((
            crate::sidebar::LocalSidebar,
            Node {
                width: px(SIDEBAR_WIDTH),
                ..default()
            },
        ))
        .id();
    app.update();
    assert_eq!(app.world().get::<Node>(palette).unwrap().top, px(12));
    let histogram = app
        .world_mut()
        .spawn((
            crate::data_vis::InferenceHistogramPanel,
            Node {
                height: px(crate::data_vis::HISTOGRAM_PANEL_HEIGHT),
                ..default()
            },
        ))
        .id();
    app.update();
    app.world_mut().resource_mut::<PalettePosition>().offset = Vec2::splat(10000.);
    app.update();
    let node = app.world().get::<Node>(palette).unwrap();
    assert!(matches!(node.left,Val::Px(x) if x>=SIDEBAR_WIDTH+12. && x<=size.x-SIDEBAR_WIDTH-12.));
    assert!(
        matches!(node.top,Val::Px(y) if y>=12. && y+58.<=size.y-crate::data_vis::HISTOGRAM_PANEL_HEIGHT-12.)
    );
    app.world_mut().despawn(sidebar);
    app.world_mut().despawn(histogram);
    app.update();
    assert!(matches!(app.world().get::<Node>(palette).unwrap().top,Val::Px(y) if y>12.));
}
#[test]
fn shift_temporarily_links_and_release_restores_selection_and_cursor() {
    use bevy::{
        picking::{backend::HitData, pointer::PointerButton},
        window::CursorIcon,
    };
    let mut app = test_app();
    let source = app
        .world_mut()
        .spawn((
            GraphNode(1),
            ScalarNode {
                val: 1.,
                name: None,
            },
            Transform::from_xyz(0., 0., 1.),
        ))
        .observe(crate::nodes::on_node_click)
        .id();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ShiftLeft);
    app.update();
    let window = app
        .world_mut()
        .query_filtered::<Entity, With<Window>>()
        .single(app.world())
        .unwrap();
    assert!(matches!(
        app.world().get::<CursorIcon>(window),
        Some(CursorIcon::Custom(_))
    ));
    let click = || Click {
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
        duration: std::time::Duration::from_millis(50),
        count: 1,
    };
    pointer(&mut app, source, Vec2::new(700., 300.), click());
    let mut links = app
        .world_mut()
        .query_filtered::<Entity, With<UnfinishedLink>>();
    assert_eq!(links.iter(app.world()).count(), 1);
    assert_eq!(app.world().resource::<Editor>().tool, Tool::Select);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::ShiftLeft);
    app.update();
    assert_eq!(links.iter(app.world()).count(), 0);
    assert!(matches!(
        app.world().get::<CursorIcon>(window),
        Some(CursorIcon::System(SystemCursorIcon::Default))
    ));
    app.world_mut().resource_mut::<Editor>().tool = Tool::Edge;
    pointer(&mut app, source, Vec2::new(700., 300.), click());
    assert_eq!(links.iter(app.world()).count(), 1);
}

#[test]
fn vector_links_reuse_empty_slots_then_stay_unassigned_and_undo_as_one_edit() {
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    let mut app = test_app();
    app.add_observer(crate::nodes::autofill_next_param);
    app.world_mut().resource_mut::<Editor>().tool = Tool::Edge;
    let sources = (1..=3)
        .map(|id| {
            app.world_mut()
                .spawn((
                    GraphNode(id),
                    Transform::from_xyz(id as f32 * 60., 100., 1.),
                    ScalarNode {
                        val: id as f64,
                        name: None,
                    },
                ))
                .observe(crate::nodes::on_node_click)
                .id()
        })
        .collect::<Vec<_>>();
    let target = app
        .world_mut()
        .spawn((
            GraphNode(4),
            Transform::from_xyz(200., 0., 1.),
            ComputeNode {
                operation: Operation::Collect,
                params: compute_params(&Operation::Collect),
            },
        ))
        .observe(crate::nodes::on_node_click)
        .id();
    app.update();
    let click = || Click {
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
        duration: std::time::Duration::from_millis(50),
        count: 1,
    };
    for (index, &source) in sources.iter().enumerate() {
        pointer(&mut app, source, Vec2::new(700., 300.), click());
        pointer(&mut app, target, Vec2::new(800., 400.), click());
        app.update();
        let params = &app.world().get::<ComputeNode>(target).unwrap().params;
        assert_eq!(params.len(), 2);
        if index < 2 {
            assert_eq!(params[index].1, Some(source));
        } else {
            assert!(params.iter().all(|param| param.1 != Some(source)));
        }
    }
    // Reconnecting an existing source must not create a duplicate element.
    pointer(&mut app, sources[2], Vec2::new(700., 300.), click());
    pointer(&mut app, target, Vec2::new(800., 400.), click());
    assert_eq!(
        app.world().get::<ComputeNode>(target).unwrap().params.len(),
        2
    );
    let unfinished = app
        .world_mut()
        .query_filtered::<Entity, With<UnfinishedLink>>()
        .single(app.world())
        .unwrap();
    app.world_mut().despawn(unfinished);
    app.world_mut()
        .resource_mut::<super::super::history::HistoryRequest>()
        .0 = Some(false);
    app.update();
    let restored = app
        .world_mut()
        .query::<(&GraphNode, &ComputeNode)>()
        .iter(app.world())
        .find(|(id, _)| id.0 == 4)
        .unwrap()
        .1;
    assert_eq!(restored.params.len(), 2);
    let mut links = app
        .world_mut()
        .query_filtered::<&GraphLink, Without<UnfinishedLink>>();
    assert_eq!(links.iter(app.world()).count(), 2);
    app.world_mut()
        .resource_mut::<super::super::history::HistoryRequest>()
        .0 = Some(true);
    app.update();
    let restored = app
        .world_mut()
        .query::<(&GraphNode, &ComputeNode)>()
        .iter(app.world())
        .find(|(id, _)| id.0 == 4)
        .unwrap()
        .1;
    assert_eq!(restored.params.len(), 2);
    let ids = restored
        .params
        .iter()
        .map(|param| app.world().get::<GraphNode>(param.1.unwrap()).unwrap().0)
        .collect::<Vec<_>>();
    assert_eq!(ids, vec![1, 2]);
    assert_eq!(links.iter(app.world()).count(), 3);
}

#[test]
fn fixed_arity_nodes_accept_links_without_replacing_filled_inputs() {
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    let mut app = test_app();
    app.add_observer(crate::nodes::autofill_next_param);
    let sources = (1..=3)
        .map(|id| {
            app.world_mut()
                .spawn((
                    GraphNode(id),
                    Transform::from_xyz(id as f32 * 60., 100., 1.),
                    ScalarNode {
                        val: id as f64,
                        name: None,
                    },
                ))
                .id()
        })
        .collect::<Vec<_>>();
    let target = app
        .world_mut()
        .spawn((
            GraphNode(4),
            Transform::from_xyz(200., 0., 1.),
            ComputeNode {
                operation: Operation::Add,
                params: vec![
                    ParamValue("first", Some(sources[0])),
                    ParamValue("second", Some(sources[1])),
                ],
            },
        ))
        .observe(crate::nodes::on_node_click)
        .id();
    let link = app
        .world_mut()
        .spawn((
            GraphLink {
                from: sources[2],
                to: None,
            },
            UnfinishedLink,
        ))
        .id();
    pointer(
        &mut app,
        target,
        Vec2::new(800., 400.),
        Click {
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
            duration: std::time::Duration::from_millis(50),
            count: 1,
        },
    );
    assert!(app.world().get::<UnfinishedLink>(link).is_none());
    assert_eq!(app.world().get::<GraphLink>(link).unwrap().to, Some(target));
    let params = &app.world().get::<ComputeNode>(target).unwrap().params;
    assert_eq!(params[0].1, Some(sources[0]));
    assert_eq!(params[1].1, Some(sources[1]));
    assert_eq!(
        app.world().get::<ComputeNode>(target).unwrap().params.len(),
        2
    );
}

#[test]
fn fit_reserves_identical_space_with_panels_closed_and_open() {
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    let mut app = test_app();
    let fit = button(&mut app, Action::Fit);
    let camera = app
        .world_mut()
        .query_filtered::<Entity, With<Camera2d>>()
        .single(app.world())
        .unwrap();
    app.world_mut().spawn((
        GraphNode(1),
        ScalarNode {
            val: 1.,
            name: None,
        },
        Transform::from_xyz(100., 200., 1.),
    ));
    let click = || Click {
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
        duration: std::time::Duration::from_millis(50),
        count: 1,
    };
    pointer(&mut app, fit, Vec2::new(900., 650.), click());
    let closed = (
        *app.world().get::<Transform>(camera).unwrap(),
        camera_scale(app.world().get::<Projection>(camera).unwrap()),
    );
    app.world_mut().spawn((
        crate::sidebar::LocalSidebar,
        Node {
            width: px(SIDEBAR_WIDTH),
            ..default()
        },
    ));
    app.world_mut().spawn((
        crate::data_vis::InferenceHistogramPanel,
        Node {
            height: px(crate::data_vis::HISTOGRAM_PANEL_HEIGHT),
            ..default()
        },
    ));
    pointer(&mut app, fit, Vec2::new(900., 650.), click());
    let open = (
        *app.world().get::<Transform>(camera).unwrap(),
        camera_scale(app.world().get::<Projection>(camera).unwrap()),
    );
    assert_eq!(closed, open);
}
#[test]
fn fit_centers_and_contains_model_in_the_reserved_canvas() {
    let mut projection = OrthographicProjection::default_2d();
    let mut transform = Transform::from_xyz(0., 0., 7.);
    let window = Vec2::new(1280., 800.);
    let min = Vec2::new(-200., -100.);
    let max = Vec2::new(400., 200.);
    fit_model(&mut projection, &mut transform, min, max, window);
    let screen = |point: Vec2| {
        let relative = (point - transform.translation.truncate()) / projection.scale;
        window / 2. + Vec2::new(relative.x, -relative.y)
    };
    assert!(screen((min + max) / 2.).distance(Vec2::new(640., 270.)) < 0.001);
    for point in [min, max] {
        let p = screen(point);
        assert!(p.x >= 340. - 0.001 && p.x <= 940. + 0.001);
        assert!(p.y >= 40. - 0.001 && p.y <= 500. + 0.001);
    }
    assert_eq!(transform.translation.z, 7.);
}

#[test]
fn inference_inspection_locks_node_and_plate_dragging_until_the_pencil_is_clicked() {
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    let mut app = test_app();
    let node = app
        .world_mut()
        .spawn((
            GraphNode(1),
            Transform::default(),
            ScalarNode {
                val: 1.,
                name: None,
            },
        ))
        .observe(crate::graph::on_node_drag)
        .id();
    let bounds = PlateBounds {
        min: Vec2::splat(100.),
        max: Vec2::splat(200.),
    };
    let mut meshes = app.world_mut().remove_resource::<Assets<Mesh>>().unwrap();
    let mut materials = app
        .world_mut()
        .remove_resource::<Assets<ColorMaterial>>()
        .unwrap();
    let plate = crate::graph::spawn_completed_plate(
        &mut app.world_mut().commands(),
        2,
        Plate {
            origin: bounds.min,
            bounds,
            data: Dataset {
                name: "No dataset".into(),
                n: 1,
                data: Default::default(),
            },
            mapping: Default::default(),
        },
        &mut meshes,
        &mut materials,
    );
    app.world_mut().insert_resource(meshes);
    app.world_mut().insert_resource(materials);
    app.world_mut().flush();
    let original_node = app.world().get::<Transform>(node).unwrap().translation;
    let original_plate = app.world().get::<Transform>(plate).unwrap().translation;
    app.world_mut().trigger(InspectModel);
    app.world_mut().flush();
    let drag = || Drag {
        button: PointerButton::Primary,
        distance: Vec2::new(25., 10.),
        delta: Vec2::new(25., 10.),
    };
    pointer(&mut app, node, Vec2::new(400., 300.), drag());
    pointer(&mut app, plate, Vec2::new(400., 300.), drag());
    assert_eq!(
        app.world().get::<Transform>(node).unwrap().translation,
        original_node
    );
    assert_eq!(
        app.world().get::<Transform>(plate).unwrap().translation,
        original_plate
    );
    assert_eq!(app.world().get::<Plate>(plate).unwrap().bounds, bounds);
    let pencil = button(&mut app, Action::Edit);
    pointer(
        &mut app,
        pencil,
        Vec2::new(320., 20.),
        Click {
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
            duration: std::time::Duration::from_millis(50),
            count: 1,
        },
    );
    pointer(&mut app, node, Vec2::new(400., 300.), drag());
    pointer(&mut app, plate, Vec2::new(400., 300.), drag());
    let delta = Vec3::new(25., -10., 0.);
    assert_eq!(
        app.world().get::<Transform>(node).unwrap().translation,
        original_node + delta
    );
    assert_eq!(
        app.world().get::<Transform>(plate).unwrap().translation,
        original_plate + delta
    );
    assert_eq!(
        app.world().get::<Plate>(plate).unwrap().bounds.min,
        bounds.min + delta.truncate()
    );
}

#[test]
fn analysis_zoom_controls_remain_visible_and_change_camera_scale() {
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    let mut app = test_app();
    let mut cameras = app
        .world_mut()
        .query_filtered::<&mut Camera, With<Camera2d>>();
    cameras
        .single_mut(app.world_mut())
        .unwrap()
        .computed
        .target_info = Some(bevy::camera::RenderTargetInfo {
        physical_size: UVec2::new(1280, 720),
        scale_factor: 1.,
    });

    let root = app
        .world_mut()
        .query_filtered::<Entity, With<AnalysisZoomControls>>()
        .single(app.world())
        .unwrap();
    assert_eq!(
        app.world().get::<Node>(root).unwrap().display,
        Display::None
    );
    app.world_mut().trigger(InspectModel);
    app.update();
    assert_eq!(
        app.world().get::<Node>(root).unwrap().display,
        Display::Flex
    );
    let mut query = app.world_mut().query::<(Entity, &ToolButton, &ChildOf)>();
    let zoom_in = query
        .iter(app.world())
        .find(|(_, b, parent)| parent.parent() == root && b.action == Action::ZoomIn)
        .unwrap()
        .0;
    let scale = |app: &mut App| {
        let mut camera = app
            .world_mut()
            .query_filtered::<&Projection, With<Camera2d>>();
        camera_scale(camera.single(app.world()).unwrap())
    };
    let before = scale(&mut app);
    pointer(
        &mut app,
        zoom_in,
        Vec2::new(SIDEBAR_WIDTH + 100., 20.),
        Click {
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
            duration: std::time::Duration::from_millis(50),
            count: 1,
        },
    );
    assert!(scale(&mut app) < before);
    assert!(app.world().resource::<EditorMode>().is_analysis());
}

#[test]
fn escape_deselects_and_canvas_focus_allows_delete_without_erasing_text_fields() {
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    let mut app = test_app();
    app.add_observer(crate::sidebar::delete_selected_node)
        .add_systems(Update, crate::sidebar::delete_selected_node_on_backspace);
    let node = app
        .world_mut()
        .spawn((
            GraphNode(50),
            Selected,
            ScalarNode {
                val: 3.,
                name: None,
            },
        ))
        .id();
    let indicator = app
        .world_mut()
        .spawn((SelectedIndicator, ChildOf(node)))
        .id();
    let field = app.world_mut().spawn(EditableText::new("123")).id();
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(field, bevy::input_focus::FocusCause::Navigated);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Delete);
    app.update();
    assert!(app.world().get_entity(node).is_ok());
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    assert!(app.world().get::<Selected>(node).is_none());
    assert!(app.world().get_entity(indicator).is_err());
    assert!(app.world().resource::<InputFocus>().get().is_none());
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .clear();
    app.world_mut().entity_mut(node).insert(Selected);
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(field, bevy::input_focus::FocusCause::Navigated);
    pointer(
        &mut app,
        node,
        Vec2::ZERO,
        Press {
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
            count: 1,
        },
    );
    assert!(app.world().resource::<InputFocus>().get().is_none());
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Backspace);
    app.update();
    assert!(app.world().get_entity(node).is_err());
    assert_eq!(
        app.world().get::<EditableText>(field).unwrap().value(),
        "123"
    );
}

#[test]
fn change_graph_enters_editing_before_applying_the_pending_edit_and_unlocks_dragging() {
    use crate::bevy_to_fugue::InferenceResultResource;
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    #[derive(Event)]
    struct AttemptEdit(Entity);
    #[derive(Resource, Default)]
    struct AppliedInMode(Option<EditorMode>);

    let mut app = test_app();
    app.init_resource::<AppliedInMode>()
        .add_observer(crate::sidebar::global::on_request_graph_change_confirmation)
        .add_observer(
            |event: On<AttemptEdit>,
             mut commands: Commands,
             results: Option<Res<InferenceResultResource>>| {
                let node = event.0;
                crate::sidebar::global::graph_change_requires_confirmation(
                    &mut commands,
                    results.as_deref(),
                    None,
                    move |world| {
                        let mode = *world.resource::<EditorMode>();
                        world.resource_mut::<AppliedInMode>().0 = Some(mode);
                        world.get_mut::<ScalarNode>(node).unwrap().val = 2.;
                    },
                );
            },
        );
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
    app.insert_resource(InferenceResultResource(
        graph.compile().unwrap().run_inference(42, 2, 0).unwrap(),
    ));
    let node = app
        .world_mut()
        .spawn((
            GraphNode(10),
            Selected,
            Transform::default(),
            ScalarNode {
                val: 1.,
                name: None,
            },
        ))
        .observe(crate::graph::on_node_drag)
        .id();
    app.world_mut().trigger(InspectModel);
    app.update();
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Analysis);

    // Cancelling an edit must leave analysis mode and its results intact.
    app.world_mut().trigger(AttemptEdit(node));
    app.world_mut().flush();
    let choice = |app: &mut App, label: &str| {
        let mut names = app.world_mut().query::<(Entity, &Name)>();
        names
            .iter(app.world())
            .find(|(_, name)| name.as_str() == label)
            .unwrap()
            .0
    };
    let keep = choice(&mut app, "Stay in analysis mode");
    let press = || Press {
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
        count: 1,
    };
    pointer(&mut app, keep, Vec2::ZERO, press());
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Analysis);
    assert!(app.world().contains_resource::<InferenceResultResource>());
    assert!(app.world().resource::<AppliedInMode>().0.is_none());

    app.world_mut().resource_mut::<Editor>().tool = Tool::Node;
    app.world_mut().trigger(AttemptEdit(node));
    app.world_mut().flush();
    let confirm = choice(&mut app, "Enter edit mode");
    pointer(&mut app, confirm, Vec2::ZERO, press());
    app.update();
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Editing);
    assert_eq!(
        app.world().resource::<AppliedInMode>().0,
        Some(EditorMode::Editing)
    );
    assert_eq!(app.world().resource::<Editor>().tool, Tool::Node);
    assert!(app.world().get::<Selected>(node).is_some());
    assert_eq!(app.world().get::<ScalarNode>(node).unwrap().val, 2.);
    assert!(!app.world().contains_resource::<InferenceResultResource>());
    let mut toolbar = app.world_mut().query_filtered::<&Node, With<Toolbar>>();
    assert_eq!(toolbar.single(app.world()).unwrap().display, Display::Flex);
    let pencil = button(&mut app, Action::Edit);
    assert_eq!(
        app.world().get::<Node>(pencil).unwrap().display,
        Display::Flex
    );

    app.world_mut().resource_mut::<Editor>().tool = Tool::Select;
    pointer(
        &mut app,
        node,
        Vec2::new(400., 300.),
        Drag {
            button: PointerButton::Primary,
            distance: Vec2::new(25., 10.),
            delta: Vec2::new(25., 10.),
        },
    );
    assert_eq!(
        app.world().get::<Transform>(node).unwrap().translation,
        Vec3::new(25., -10., 0.)
    );
}

#[test]
fn clicking_away_from_a_selected_node_closes_sidebar_without_creating_a_node() {
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    let mut app = test_app();
    app.add_observer(crate::sidebar::reload_sidebar);
    let canvas = app
        .world_mut()
        .query_filtered::<Entity, With<Canvas>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .entity_mut(canvas)
        .observe(crate::nodes::on_background_click);
    let node = app
        .world_mut()
        .spawn((
            GraphNode(1),
            Transform::default(),
            ScalarNode {
                val: 1.,
                name: None,
            },
        ))
        .id();
    for tool in [Tool::Select, Tool::Node] {
        app.world_mut().resource_mut::<Editor>().tool = tool;
        app.world_mut().entity_mut(node).insert(Selected);
        app.world_mut()
            .spawn((crate::sidebar::LocalSidebar, Node::default()));
        pointer(
            &mut app,
            canvas,
            Vec2::new(700., 300.),
            Click {
                button: PointerButton::Primary,
                hit: HitData::new(canvas, 0., Some(Vec3::ZERO), None),
                duration: std::time::Duration::from_millis(50),
                count: 1,
            },
        );
        assert!(app.world().get::<Selected>(node).is_none());
        assert_eq!(
            app.world_mut()
                .query::<&GraphNode>()
                .iter(app.world())
                .count(),
            1
        );
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<crate::sidebar::LocalSidebar>>()
                .iter(app.world())
                .count(),
            0
        );
    }
}

#[test]
fn shift_click_pairs_categorical_and_observed_nodes_in_either_order() {
    use crate::{
        bayesian_core::{GraphIR, InferenceResult, NodeIR, ParamIR, PlateIR, Value},
        bevy_to_fugue::{GraphIRResource, InferenceResultResource},
        data_vis::*,
    };
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    use std::{collections::HashMap, sync::Arc};
    let mut app = test_app();
    app.init_resource::<HistogramBinCount>()
        .add_observer(open_histogram_panel)
        .add_observer(close_histogram_panel)
        .add_observer(open_joint_distribution_view);
    let mut graph = GraphIR::new();
    graph.nodes.insert(1, NodeIR::Scalar { value: 0. });
    graph.nodes.insert(2, NodeIR::Scalar { value: 1. });
    graph.nodes.insert(
        3,
        NodeIR::Constant {
            value: Value::RealVector(vec![0.5, 0.5].into()),
        },
    );
    graph.nodes.insert(
        4,
        NodeIR::Random {
            dist_type: "Categorical".into(),
            params: vec![ParamIR { from_node: 3 }],
        },
    );
    graph.nodes.insert(
        5,
        NodeIR::Random {
            dist_type: "Normal".into(),
            params: vec![ParamIR { from_node: 1 }, ParamIR { from_node: 2 }],
        },
    );
    graph.plates.insert(
        9,
        PlateIR {
            id: 9,
            n: 3,
            nodes: vec![4, 5],
            plates: vec![],
            data: HashMap::from([("measurement".into(), vec![-2., 0., 2.])]),
            mapping: HashMap::from([(5, "measurement".into())]),
        },
    );
    let compiled = graph.compile().unwrap();
    let result = InferenceResult {
        seed: 1,
        n_samples: 2,
        n_warmup: 0,
        samples_by_node: HashMap::from([(
            4,
            vec![Arc::from(vec![0., 1., 1.]), Arc::from(vec![1., 1., 0.])],
        )]),
        node_extents: compiled.posterior_node_extents(),
        node_shapes: compiled.node_shapes().clone(),
        traces: vec![],
    };
    app.insert_resource(GraphIRResource(compiled))
        .insert_resource(InferenceResultResource(result));
    let z = app
        .world_mut()
        .spawn((
            GraphNode(4),
            Transform::from_xyz(240., -80., 1.),
            GlobalTransform::from_xyz(240., -80., 1.),
            RandomNode {
                name: Some("z".into()),
                dist_type: "Categorical".into(),
                params: vec![],
            },
        ))
        .observe(crate::nodes::on_node_click)
        .id();
    let observed = app
        .world_mut()
        .spawn((
            GraphNode(5),
            ObservedNode,
            Transform::from_xyz(-160., 90., 1.),
            GlobalTransform::from_xyz(-160., 90., 1.),
            RandomNode {
                name: Some("x".into()),
                dist_type: "Normal".into(),
                params: vec![],
            },
        ))
        .observe(crate::nodes::on_node_click)
        .id();
    app.world_mut().trigger(InspectModel);
    app.world_mut().flush();
    let click = || Click {
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
        duration: std::time::Duration::from_millis(50),
        count: 1,
    };
    for (first, second, subject) in [
        (z, observed, HistogramSubject::Node(4)),
        (observed, z, HistogramSubject::ObservedData(5)),
    ] {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        app.world_mut().trigger(CloseHistogramPanel);
        app.world_mut().flush();
        pointer(&mut app, first, Vec2::new(600., 300.), click());
        assert_eq!(
            app.world_mut()
                .query::<&HistogramView>()
                .single(app.world())
                .unwrap()
                .subject,
            subject
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ShiftLeft);
        pointer(&mut app, second, Vec2::new(700., 300.), click());
        let joint = app
            .world_mut()
            .query::<&JointDistributionView>()
            .single(app.world())
            .unwrap();
        assert_eq!((joint.x_node_id, joint.y_node_id), (5, 4));
        let indicator = app
            .world_mut()
            .query_filtered::<&ChildOf, With<JointSelectedIndicator>>()
            .single(app.world())
            .unwrap();
        assert_eq!(indicator.parent(), second);
        // Lasso/live refreshes must retain the ring instead of respawning an
        // identity-world-transform mesh for one frame at the graph origin.
        let (ring, world_position, local) = app
            .world_mut()
            .query_filtered::<(Entity, &GlobalTransform, &Transform), With<JointSelectedIndicator>>(
            )
            .single(app.world())
            .map(|(entity, global, local)| (entity, *global, *local))
            .unwrap();
        let expected = app
            .world()
            .get::<GlobalTransform>(second)
            .unwrap()
            .mul_transform(local);
        assert_eq!(world_position.translation(), expected.translation());
        let mesh_count = app.world().resource::<Assets<Mesh>>().len();
        for _ in 0..3 {
            app.world_mut().trigger(OpenJointDistributionView {
                x_node_id: 5,
                y_node_id: 4,
            });
            app.world_mut().flush();
            let current = app
                .world_mut()
                .query_filtered::<Entity, With<JointSelectedIndicator>>()
                .single(app.world())
                .unwrap();
            assert_eq!(current, ring);
        }
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), mesh_count);
        let mut labels = app.world_mut().query::<&Text>();
        assert!(
            labels
                .iter(app.world())
                .any(|text| text.0.contains("measurement (observed)"))
        );
        assert!(
            !app.world()
                .resource::<InferenceResultResource>()
                .0
                .samples_by_node
                .contains_key(&5)
        );
    }
    // Row clicks link the original data point and retain the live sidebar's scroll.
    let sidebar = app
        .world_mut()
        .query_filtered::<Entity, With<JointDistributionView>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .get_mut::<ScrollPosition>(sidebar)
        .unwrap()
        .0
        .y = 123.;
    let row = app
        .world_mut()
        .query::<(Entity, &Name)>()
        .iter(app.world())
        .find(|(_, name)| name.as_str() == "inferred_class_row_1")
        .unwrap()
        .0;
    pointer(&mut app, row, Vec2::ZERO, click());
    assert!(
        app.world()
            .resource::<PlateIndexSelections>()
            .contains(9, 1)
    );
    let scroll = app
        .world_mut()
        .query_filtered::<&ScrollPosition, With<JointDistributionView>>()
        .single(app.world())
        .unwrap();
    assert_eq!(scroll.0.y, 123.);
    let plot = app
        .world_mut()
        .query::<&HistogramPlot>()
        .single(app.world())
        .unwrap();
    assert_eq!(
        plot.highlighted_bins
            .as_ref()
            .unwrap()
            .iter()
            .map(|b| b.count)
            .sum::<f64>(),
        1.
    );

    // A class selection must also reach the ordinary observed-data histogram.
    app.insert_resource(SampleSelections {
        entries: vec![SampleSelection {
            source: SelectionSource::Histogram {
                node_id: 4,
                lower: -0.5,
                upper: 0.5,
            },
            context_plate_ids: vec![9],
            context_instance_paths: vec![vec![0], vec![1], vec![2]],
            draws_by_instance: HashMap::from([
                (vec![0], std::collections::HashSet::from([0])),
                (vec![2], std::collections::HashSet::from([1])),
            ]),
        }],
    });
    app.world_mut().remove_resource::<PlateIndexSelections>();
    app.world_mut().trigger(OpenHistogramPanel {
        subject: HistogramSubject::ObservedData(5),
        clear_toasts: false,
    });
    app.world_mut().flush();
    let plot = app
        .world_mut()
        .query::<&HistogramPlot>()
        .single(app.world())
        .unwrap();
    assert_eq!(plot.samples.len(), 3);
    assert_eq!(
        plot.highlighted_bins
            .as_ref()
            .unwrap()
            .iter()
            .map(|b| b.count)
            .sum::<f64>(),
        1.
    );
    assert_eq!(
        plot.highlighted_bins
            .as_ref()
            .unwrap()
            .iter()
            .filter(|b| b.count > 0.)
            .count(),
        2
    );
}

#[test]
fn analysis_sidebar_and_pencil_require_entering_edit_mode_before_deleting_draws() {
    use crate::{
        bayesian_core::InferenceResult, bevy_to_fugue::InferenceResultResource, sidebar::*,
    };
    use bevy::{
        picking::{backend::HitData, pointer::PointerButton},
        text::EditableText,
    };
    let mut app = test_app();
    app.add_observer(reload_sidebar)
        .add_observer(crate::sidebar::confirmation::on_request_graph_change_confirmation)
        .add_observer(crate::data_vis::close_histogram_panel);
    let node = app
        .world_mut()
        .spawn((
            GraphNode(10),
            Selected,
            Transform::default(),
            ScalarNode {
                val: 1.,
                name: None,
            },
        ))
        .id();
    app.insert_resource(InferenceResultResource(InferenceResult {
        seed: 1,
        n_samples: 2,
        n_warmup: 0,
        samples_by_node: Default::default(),
        node_extents: Default::default(),
        node_shapes: Default::default(),
        traces: vec![],
    }));
    app.world_mut().trigger(ReloadSidebar);
    app.world_mut().flush();
    let field = app
        .world_mut()
        .query_filtered::<Entity, With<ScalarValueTextbox>>()
        .single(app.world())
        .unwrap();
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(field, bevy::input_focus::FocusCause::Navigated);
    app.world_mut().trigger(InspectModel);
    app.update();
    assert!(app.world().resource::<InputFocus>().get().is_none());
    assert_eq!(
        app.world()
            .get::<bevy::input_focus::tab_navigation::TabIndex>(field)
            .unwrap()
            .0,
        -1
    );
    let named = |app: &mut App, value: &str| {
        app.world_mut()
            .query::<(Entity, &Name)>()
            .iter(app.world())
            .find(|(_, n)| n.as_str() == value)
            .unwrap()
            .0
    };
    let tooltip = named(&mut app, "mode_switch_tooltip");
    assert_eq!(
        app.world().get::<Text>(tooltip).unwrap().0,
        "switch to edit mode"
    );
    let shade = named(&mut app, "analysis_sidebar_shade");
    let shade_node = app.world().get::<Node>(shade).unwrap();
    assert_eq!(shade_node.display, Display::Flex);
    assert_eq!(shade_node.height, percent(100.));
    assert_eq!(shade_node.width, px(SIDEBAR_WIDTH));
    assert!(app.world().get::<ChildOf>(shade).is_none());
    let guard = named(&mut app, "analysis_sidebar_guard");
    assert_eq!(
        app.world().get::<Node>(guard).unwrap().display,
        Display::Flex
    );
    let press = || Press {
        button: PointerButton::Primary,
        hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
        count: 1,
    };
    pointer(&mut app, guard, Vec2::ZERO, press());
    assert!(app.world().contains_resource::<InferenceResultResource>());
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Analysis);
    assert_eq!(app.world().get::<EditableText>(field).unwrap().value(), "1");
    let cancel = named(&mut app, "Stay in analysis mode");
    pointer(&mut app, cancel, Vec2::ZERO, press());
    assert!(app.world().contains_resource::<InferenceResultResource>());
    app.world_mut().trigger(EditModel::Pencil);
    app.world_mut().flush();
    let confirm = named(&mut app, "Enter edit mode");
    pointer(&mut app, confirm, Vec2::ZERO, press());
    app.update();
    assert!(!app.world().contains_resource::<InferenceResultResource>());
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Editing);
    assert_eq!(app.world().get::<ScalarNode>(node).unwrap().val, 1.);
    assert_eq!(
        app.world().get::<Text>(tooltip).unwrap().0,
        "run inference to enter analysis mode"
    );
    let guard = named(&mut app, "analysis_sidebar_guard");
    assert_eq!(
        app.world().get::<Node>(guard).unwrap().display,
        Display::None
    );
}

#[test]
fn mode_button_keeps_pencil_in_analysis_and_shows_its_next_action_beside_the_cursor() {
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    let mut app = test_app();
    let mode_button = button(&mut app, Action::Edit);
    assert_eq!(
        app.world().get::<Node>(mode_button).unwrap().display,
        Display::Flex
    );
    let mut icon = app
        .world_mut()
        .query_filtered::<&ImageNode, With<ModeIcon>>();
    assert_eq!(
        icon.single(app.world()).unwrap().image,
        app.world().resource::<ModeIcons>().pencil
    );
    app.world_mut()
        .query::<&mut Window>()
        .single_mut(app.world_mut())
        .unwrap()
        .set_cursor_position(Some(Vec2::new(500., 200.)));
    *app.world_mut().get_mut::<Interaction>(mode_button).unwrap() = Interaction::Hovered;
    app.update();
    let mut tooltip = app
        .world_mut()
        .query_filtered::<(&Node, &Text), With<ModeTooltip>>();
    let (node, text) = tooltip.single(app.world()).unwrap();
    assert_eq!(node.display, Display::Flex);
    assert_eq!(node.left, px(514.));
    assert_eq!(text.0, "run inference to enter analysis mode");
    pointer(
        &mut app,
        mode_button,
        Vec2::new(500., 200.),
        Click {
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
            duration: std::time::Duration::from_millis(50),
            count: 1,
        },
    );
    app.update();
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Editing);
    app.world_mut().trigger(InspectModel);
    app.update();
    assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Analysis);
    assert_eq!(
        icon.single(app.world()).unwrap().image,
        app.world().resource::<ModeIcons>().pencil
    );
    assert_eq!(
        tooltip.single(app.world()).unwrap().1.0,
        "switch to edit mode"
    );
    assert!(
        !app.world_mut()
            .query::<&Name>()
            .iter(app.world())
            .any(|name| name.as_str() == "canvas_mode_label")
    );
}

#[test]
fn editing_observed_nodes_opens_live_data_histograms_without_inference() {
    use crate::data_vis::{
        HistogramBinCount, HistogramSubject, HistogramView, close_histogram_panel,
        open_histogram_panel,
    };
    use bevy::picking::{backend::HitData, pointer::PointerButton};
    use std::collections::HashMap;
    let mut app = test_app();
    app.init_resource::<HistogramBinCount>()
        .add_observer(open_histogram_panel)
        .add_observer(close_histogram_panel);
    let mut nodes = Vec::new();
    for id in 1..=4 {
        let mut node = app
            .world_mut()
            .spawn((GraphNode(id), Transform::from_xyz(id as f32 * 60., 0., 1.)));
        if id % 2 == 1 {
            node.insert(ScalarNode {
                val: 0.,
                name: None,
            });
        } else {
            node.insert(RandomNode {
                name: None,
                dist_type: "Normal".into(),
                params: compute_params(&Operation::Add),
            });
        }
        nodes.push(node.observe(crate::nodes::on_node_click).id());
    }
    app.world_mut().spawn((
        GraphNode(10),
        Plate {
            origin: Vec2::ZERO,
            bounds: PlateBounds {
                min: Vec2::splat(-500.),
                max: Vec2::splat(500.),
            },
            data: Dataset {
                name: "test".into(),
                n: 3,
                data: HashMap::from([("value".into(), vec![1., 2., 3.])]),
            },
            mapping: HashMap::from([(nodes[0], "value".into()), (nodes[1], "value".into())]),
        },
    ));
    for (index, &node) in nodes.iter().enumerate() {
        pointer(
            &mut app,
            node,
            Vec2::new(700., 300.),
            Click {
                button: PointerButton::Primary,
                hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
                duration: std::time::Duration::from_millis(50),
                count: 1,
            },
        );
        let mut views = app.world_mut().query::<&HistogramView>();
        if index < 2 {
            assert_eq!(
                views.single(app.world()).unwrap().subject,
                HistogramSubject::ObservedData(index as u32 + 1)
            );
        } else {
            assert_eq!(views.iter(app.world()).count(), 0);
        }
        assert!(
            !app.world()
                .contains_resource::<crate::bevy_to_fugue::InferenceResultResource>()
        );
        assert_eq!(*app.world().resource::<EditorMode>(), EditorMode::Editing);
    }
}
