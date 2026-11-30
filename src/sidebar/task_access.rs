//! Study PINs select a task; unrestricted mode preserves the original editor.
use super::*;
use bevy::input_focus::InputFocus;

pub(crate) const COIN_TUTORIAL_PIN: &str = "101010"; // Alternating binary coin outcomes.
pub(crate) const LOGISTIC_CONSTRUCTION_PIN: &str = "731059"; // Sigmoid(1), rounded to six decimals.
pub(crate) const MIXTURE_DEBUGGING_PIN: &str = "112358"; // The first Fibonacci numbers.
pub(crate) const FULL_ACCESS_PIN: &str = "314159";

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TaskAccess {
    #[default]
    Locked,
    CoinTutorial,
    LogisticConstruction,
    MixtureDebugging,
    Full,
}

impl TaskAccess {
    fn from_pin(pin: &str) -> Option<Self> {
        match pin.trim() {
            COIN_TUTORIAL_PIN => Some(Self::CoinTutorial),
            LOGISTIC_CONSTRUCTION_PIN => Some(Self::LogisticConstruction),
            MIXTURE_DEBUGGING_PIN => Some(Self::MixtureDebugging),
            FULL_ACCESS_PIN => Some(Self::Full),
            _ => None,
        }
    }

    pub(crate) fn allows_dataset(self, name: &str) -> bool {
        name == "No dataset"
            || self == Self::Full
            || (self == Self::CoinTutorial && name == "coin_flips.csv")
            || (self == Self::LogisticConstruction && name == "component_failures.csv")
            || (self == Self::MixtureDebugging && name == "parcel_weights.csv")
    }
}

#[derive(Component)]
pub(crate) struct TaskPinInput;

#[derive(Component)]
pub(crate) struct PresetAccessButton;

#[derive(Component)]
pub(crate) struct TaskAccessStatus;

#[derive(Event)]
pub(crate) struct SubmitTaskPin;

pub(super) fn spawn_controls(commands: &mut Commands, sidebar: Entity) {
    let controls = commands
        .spawn(Node {
            width: percent(100.),
            flex_direction: FlexDirection::Column,
            row_gap: px(6.),
            margin: px(8.).bottom(),
            ..default()
        })
        .id();
    commands.entity(sidebar).add_child(controls);
    commands.entity(controls).with_children(|parent| {
        parent.spawn((
            Text::new("Task PIN"),
            text_font(),
            TextColor(NODE_NAME_COLOR),
        ));
        parent.spawn((
            TaskPinInput,
            Name::new("task_pin_input"),
            EditableText::new(""),
            TabIndex(10),
            TextCursorStyle::default(),
            TextLayout::no_wrap(),
            text_font(),
            TextColor(Color::WHITE),
            Node {
                width: percent(100.),
                min_height: px(30.),
                padding: px(4.).all(),
                border: px(1.).all(),
                ..default()
            },
            BackgroundColor(super::dropdown::FIELD_SURFACE),
            BorderColor::all(Color::from(SLATE_300)),
        ));
        parent
            .spawn(super::dropdown::button("submit_task_pin", "Open task"))
            .observe(|mut event: On<Pointer<Press>>, mut commands: Commands| {
                event.propagate(false);
                commands.trigger(SubmitTaskPin);
            });
        parent.spawn((
            TaskAccessStatus,
            Text::new("Enter your task PIN to begin."),
            text_font(),
            TextColor(NODE_NAME_COLOR),
            Pickable::IGNORE,
        ));
    });
}

pub(crate) fn on_pin_enter(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    inputs: Query<(), With<TaskPinInput>>,
    mut commands: Commands,
) {
    if keys.just_pressed(KeyCode::Enter)
        && focus.get().is_some_and(|entity| inputs.contains(entity))
    {
        commands.trigger(SubmitTaskPin);
    }
}

pub(crate) fn on_submit_pin(
    _: On<SubmitTaskPin>,
    mut commands: Commands,
    mut input: Single<&mut EditableText, With<TaskPinInput>>,
    mut focus: ResMut<InputFocus>,
    mut access: ResMut<TaskAccess>,
    graph: Query<(), With<GraphNode>>,
) {
    let Some(next) = TaskAccess::from_pin(&input.value().to_string()) else {
        commands.trigger(crate::ui::ErrorToast {
            text: "PIN not recognized. Check your task instructions and try again.".into(),
            color: ERR_COLOR,
        });
        return;
    };
    input.clear();
    focus.clear();
    commands.trigger(CloseContextMenus);
    if next == TaskAccess::Full {
        *access = next;
        return;
    }
    let (load, confirmation) = match next {
        TaskAccess::CoinTutorial => (
            LoadPreset::coin_tutorial(),
            RequestPresetConfirmation::coin_tutorial(),
        ),
        TaskAccess::LogisticConstruction => (
            LoadPreset::logistic_construction(),
            RequestPresetConfirmation::logistic_construction(),
        ),
        TaskAccess::MixtureDebugging => (
            LoadPreset::mixture_debugging(),
            RequestPresetConfirmation::mixture_debugging(),
        ),
        _ => return,
    };
    if graph.is_empty() {
        commands.trigger(load);
    } else {
        // Reuse the existing replacement confirmation before discarding a model.
        commands.trigger(confirmation);
    }
}

pub(crate) fn sync_access_controls(
    access: Res<TaskAccess>,
    mut buttons: Query<&mut Node, With<PresetAccessButton>>,
    mut labels: Query<&mut Text, With<TaskAccessStatus>>,
) {
    if !access.is_changed() {
        return;
    }
    for mut node in &mut buttons {
        node.display = if *access == TaskAccess::Full {
            Display::Flex
        } else {
            Display::None
        };
    }
    for mut label in &mut labels {
        **label = match *access {
            TaskAccess::Locked => "Enter your task PIN to begin.",
            TaskAccess::CoinTutorial => "Coin-flip tutorial",
            TaskAccess::LogisticConstruction => "Regression construction",
            TaskAccess::MixtureDebugging => "Mixture debugging",
            TaskAccess::Full => "Full access",
        }
        .into();
    }
}

#[cfg(test)]
#[path = "tests/task_access.rs"]
mod tests;
