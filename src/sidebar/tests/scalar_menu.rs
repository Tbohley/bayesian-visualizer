use super::*;
use crate::ui::history::{HistoryPlugin, HistoryRequest};
#[test]
fn integer_type_toggle_rejects_fractional_values_and_survives_undo_redo() {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::asset::AssetPlugin::default(),
        HistoryPlugin,
    ))
    .init_resource::<Assets<Mesh>>()
    .init_resource::<Assets<ColorMaterial>>()
    .init_resource::<InputFocus>()
    .init_resource::<ButtonInput<MouseButton>>()
    .add_observer(toggle_scalar_type)
    .add_observer(reload_sidebar);
    let entity = app
        .world_mut()
        .spawn((
            GraphNode(1),
            Transform::default(),
            ScalarNode {
                val: 0.5,
                name: None,
            },
        ))
        .id();
    app.update();
    app.world_mut().trigger(ToggleScalarType(entity));
    app.world_mut().flush();
    assert!(app.world().get::<IntegerScalar>(entity).is_none());
    app.world_mut().get_mut::<ScalarNode>(entity).unwrap().val = 20.;
    app.update();
    app.world_mut().trigger(ToggleScalarType(entity));
    app.world_mut().flush();
    app.update();
    assert!(app.world().get::<IntegerScalar>(entity).is_some());
    app.world_mut().resource_mut::<HistoryRequest>().0 = Some(false);
    app.update();
    let mut nodes = app.world_mut().query::<(Entity, &ScalarNode)>();
    let restored = nodes.single(app.world()).unwrap().0;
    assert!(app.world().get::<IntegerScalar>(restored).is_none());
    app.world_mut().resource_mut::<HistoryRequest>().0 = Some(true);
    app.update();
    let mut nodes = app.world_mut().query::<(Entity, &ScalarNode)>();
    let (restored, value) = nodes.single(app.world()).unwrap();
    assert_eq!(value.val, 20.);
    assert!(app.world().get::<IntegerScalar>(restored).is_some());
}

fn blur_app(integer: bool) -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::asset::AssetPlugin::default(),
        HistoryPlugin,
    ))
    .init_resource::<Assets<Mesh>>()
    .init_resource::<Assets<ColorMaterial>>()
    .init_resource::<InputFocus>()
    .init_resource::<ButtonInput<MouseButton>>()
    .add_observer(commit_scalar_value)
    .add_observer(commit_scalar_on_click_away);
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
    if integer {
        app.world_mut().entity_mut(node).insert(IntegerScalar);
    }
    let field = app
        .world_mut()
        .spawn((
            ScalarValueTextbox,
            ScalarValueTarget {
                node,
                submitted: "1".into(),
            },
            EditableText::new("1"),
        ))
        .observe(commit_scalar_on_focus_lost)
        .id();
    app.update();
    (app, node, field)
}

fn press_field(app: &mut App, target: Entity) {
    use bevy::{
        camera::NormalizedRenderTarget,
        picking::{
            backend::HitData,
            pointer::{Location, PointerButton, PointerId},
        },
        window::WindowRef,
    };
    app.world_mut().trigger(Pointer::new(
        PointerId::Mouse,
        Location {
            target: NormalizedRenderTarget::Window(
                WindowRef::Entity(Entity::PLACEHOLDER)
                    .normalize(None)
                    .unwrap(),
            ),
            position: Vec2::ZERO,
        },
        Press {
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0., None, None),
            count: 1,
        },
        target,
    ));
    app.world_mut().flush();
}

#[test]
fn clicking_away_saves_original_constant_before_its_field_is_removed_and_supports_undo() {
    let (mut app, node, field) = blur_app(false);
    let other = app
        .world_mut()
        .spawn((
            GraphNode(2),
            Transform::default(),
            ScalarNode {
                val: 9.,
                name: None,
            },
            Selected,
        ))
        .id();
    app.update();
    *app.world_mut().get_mut::<EditableText>(field).unwrap() = EditableText::new("7.5");
    press_field(&mut app, field);
    assert_eq!(app.world().get::<ScalarNode>(node).unwrap().val, 1.);
    press_field(&mut app, other);
    app.world_mut().despawn(field);
    app.update();
    assert_eq!(app.world().get::<ScalarNode>(node).unwrap().val, 7.5);
    assert_eq!(app.world().get::<ScalarNode>(other).unwrap().val, 9.);
    app.world_mut().resource_mut::<HistoryRequest>().0 = Some(false);
    app.update();
    let mut nodes = app.world_mut().query::<(&GraphNode, &ScalarNode)>();
    assert_eq!(
        nodes
            .iter(app.world())
            .find(|(id, _)| id.0 == 1)
            .unwrap()
            .1
            .val,
        1.
    );
}

#[test]
fn focus_loss_saves_valid_integer_edits_and_rejects_invalid_values() {
    let (mut app, node, field) = blur_app(true);
    for (text, expected) in [
        ("-3", -3.),
        ("1.5", -3.),
        ("nope", -3.),
        ("9007199254740992", -3.),
        ("", -3.),
    ] {
        *app.world_mut().get_mut::<EditableText>(field).unwrap() = EditableText::new(text);
        app.world_mut().trigger(FocusLost { entity: field });
        app.world_mut().flush();
        assert_eq!(app.world().get::<ScalarNode>(node).unwrap().val, expected);
    }
    app.world_mut().entity_mut(node).remove::<IntegerScalar>();
    for text in ["NaN", "inf", "-inf"] {
        *app.world_mut().get_mut::<EditableText>(field).unwrap() = EditableText::new(text);
        app.world_mut().trigger(FocusLost { entity: field });
        app.world_mut().flush();
        assert_eq!(app.world().get::<ScalarNode>(node).unwrap().val, -3.);
    }
}
