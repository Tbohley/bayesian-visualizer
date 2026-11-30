//! Editor state and plugin wiring; specialized systems live in submodules.
mod creation;
mod edges;
mod icons;
mod input;
mod navigation;
mod toolbar;

pub use edges::on_edge_click;
pub(crate) use navigation::fit_model;
pub use navigation::{
    camera_scale, on_canvas_drag, on_canvas_drag_end, on_canvas_drag_start, over_ui,
};

use creation::*;
use edges::*;
use icons::*;
use input::*;
use navigation::*;
use toolbar::*;

use crate::{constants::*, graph::*, nodes::*, sidebar::CloseContextMenus};
use bevy::{
    input::{
        ButtonInput,
        mouse::{MouseScrollUnit, MouseWheel},
    },
    input_focus::InputFocus,
    prelude::*,
    text::EditableText,
    window::{CursorIcon, CustomCursor, CustomCursorImage, SystemCursorIcon},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Select,
    Node,
    Edge,
    Plate,
}
#[derive(Resource, Default)]
pub struct Editor {
    pub tool: Tool,
    pub panning: bool,
    pub dragged: bool,
}
impl Editor {
    pub fn effective_tool(&self, keys: &ButtonInput<KeyCode>) -> Tool {
        if self.tool == Tool::Select && keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight])
        {
            Tool::Edge
        } else {
            self.tool
        }
    }
}

#[derive(Component)]
pub struct Toolbar;
#[derive(Component)]
struct EditModelButton;
#[derive(Component)]
struct AnalysisZoomControls;
#[derive(Component)]
struct ModeIcon;
#[derive(Component)]
struct ModeTooltip;
#[derive(Resource)]
struct ModeIcons {
    pencil: Handle<Image>,
    analysis: Handle<Image>,
}
/// Interaction mode is independent of whether retained inference results exist.
/// Editing permits graph manipulation; Analysis permits inspection and navigation.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditorMode {
    #[default]
    Editing,
    Analysis,
}

impl EditorMode {
    pub fn is_analysis(&self) -> bool {
        *self == Self::Analysis
    }
}
#[derive(Event)]
pub struct InspectModel;
#[derive(Event)]
pub enum EditModel {
    /// Request editing; inference draws must be discarded before switching.
    Pencil,
    /// Results have been discarded; preserve context for the pending graph edit.
    ConfirmedChange,
}
#[derive(Component)]
struct ToolHint;
#[derive(Component)]
struct ZoomLabel;
#[derive(Component)]
pub struct NodeTypeLabel;
#[derive(Component)]
struct ToolbarTip;
#[derive(Component)]
struct NodeAdderPreview;
#[derive(Component)]
struct NodeTypeMenu;
#[derive(Component)]
struct NodeTypeOption(NodeType);
#[derive(Component)]
struct NodeDragGhost;
#[derive(Resource, Default)]
struct NodeDrag {
    active: Option<NodeType>,
}
#[derive(Resource, Default)]
struct DismissedHint(Option<Action>);
#[derive(Resource)]
struct LinkCursors {
    start: Handle<Image>,
    finish: Handle<Image>,
}
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Action {
    Grip,
    Edit,
    Analyze,
    Tool(Tool),
    NodeType,
    Undo,
    Redo,
    ZoomIn,
    ZoomOut,
    Fit,
}
#[derive(Component)]
struct ToolButton {
    action: Action,
    tip: &'static str,
}
#[derive(Resource, Default)]
struct PalettePosition {
    offset: Vec2,
    panel_state: u8,
}

pub struct EditorPlugin;
impl Plugin for EditorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Editor>()
            .init_resource::<EditorMode>()
            .init_resource::<PalettePosition>()
            .init_resource::<NodeDrag>()
            .init_resource::<DismissedHint>()
            .add_observer(clear_canvas_focus)
            .add_observer(open_node_type_menu)
            .add_observer(inspect_model)
            .add_observer(edit_model)
            .add_observer(crate::nodes::open_node_inspection)
            .add_observer(close_node_menu_on_outside_press)
            .add_plugins(super::history::HistoryPlugin)
            .add_systems(Startup, (spawn_toolbar, super::grid::spawn_grid))
            .add_systems(
                Update,
                (follow_canvas, super::grid::update_grid).after(wheel_navigation),
            )
            .add_systems(Update, position_toolbar_hint.after(position_toolbar))
            .add_systems(
                PreUpdate,
                reset_gesture.before(bevy::picking::PickingSystems::ProcessInput),
            )
            .add_systems(
                Update,
                (
                    editor_keys,
                    wheel_navigation,
                    update_toolbar,
                    position_toolbar,
                    update_edit_button,
                    update_mode_toggle,
                    crate::sidebar::update_analysis_controls,
                    update_editor_cursor.after(editor_keys),
                    update_edge_preview,
                    highlight_edges,
                    update_node_adder,
                    style_node_options,
                ),
            );
    }
}

fn inspect_model(
    _: On<InspectModel>,
    mut view: ResMut<EditorMode>,
    mut editor: ResMut<Editor>,
    mut drag: ResMut<NodeDrag>,
    mut commands: Commands,
    unfinished: Query<Entity, Or<(With<UnfinishedLink>, With<PlateDraft>, With<NodeDragGhost>)>>,
    focus: Option<ResMut<bevy::input_focus::InputFocus>>,
) {
    *view = EditorMode::Analysis;
    editor.tool = Tool::Select;
    editor.panning = false;
    drag.active = None;
    if let Some(mut focus) = focus {
        focus.clear();
    }
    for entity in &unfinished {
        commands.entity(entity).despawn();
    }
    commands.trigger(CloseContextMenus);
}

fn edit_model(
    event: On<EditModel>,
    mut view: ResMut<EditorMode>,
    mut editor: ResMut<Editor>,
    mut palette: ResMut<PalettePosition>,
    mut commands: Commands,
    sidebars: Query<Entity, With<crate::sidebar::LocalSidebar>>,
    selected: Query<Entity, With<Selected>>,
    indicators: Query<Entity, With<SelectedIndicator>>,
    results: Option<Res<crate::bevy_to_fugue::InferenceResultResource>>,
    job: Option<Res<crate::bevy_to_fugue::InferenceJob>>,
) {
    if matches!(event.event(), EditModel::Pencil) && (results.is_some() || job.is_some()) {
        crate::sidebar::confirmation::request_editing_mode(&mut commands, None, |world| {
            world.trigger(crate::sidebar::ReloadSidebar);
        });
        return;
    }
    *view = EditorMode::Editing;
    editor.panning = false;
    editor.dragged = false;
    palette.offset = Vec2::ZERO;
    // A confirmed edit retains its original selection, tool and link endpoints.
    // They may be needed by the pending action that is applied immediately next.
    if matches!(event.event(), EditModel::ConfirmedChange) {
        commands.trigger(crate::data_vis::CloseHistogramPanel);
        commands.trigger(CloseContextMenus);
        return;
    }
    editor.tool = Tool::Select;
    for entity in &selected {
        commands.entity(entity).remove::<Selected>();
    }
    for entity in &indicators {
        commands.entity(entity).despawn();
    }
    for entity in &sidebars {
        commands.entity(entity).despawn();
    }
    commands.trigger(crate::data_vis::CloseHistogramPanel);
    commands.trigger(CloseContextMenus);
}

fn font(size: f32) -> TextFont {
    TextFont {
        font_size: size.into(),
        ..text_font()
    }
}
const INK: Color = Color::srgb(0.25, 0.30, 0.39);

#[cfg(test)]
#[path = "tests/editor.rs"]
mod tests;
