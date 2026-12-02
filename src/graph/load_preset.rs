use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;

use super::*;
use crate::bevy_to_fugue::{
    GraphIRResource, InferenceJob, InferenceResultResource, InferenceStatusResource,
};
use crate::constants::*;
use crate::data_vis::{
    CloseHistogramPanel, InferenceHistogramPanel, PlateIndexSelections, SampleSelections,
};
use crate::nodes::*;
use crate::sidebar::task_access::TaskAccess;
use crate::sidebar::{
    CloseContextMenus, ContextMenu, Datasets, LocalSidebar, ReloadSidebar,
    SetInferenceControlsEnabled,
};
use crate::ui::{ErrorToast, ErrorToastBox};
use bevy::prelude::*;

const NO_DATASET: &str = "No dataset";

/// A bundled, declarative graph description. Node references use stable IDs,
/// never Bevy entities, so catalog entries remain reproducible across runs.
pub struct GraphPreset {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub study_condition: Option<&'static str>,
    pub nodes: Vec<PresetNode>,
    pub plates: Vec<PresetPlate>,
}

pub enum PresetNode {
    Random {
        id: u32,
        position: [f32; 2],
        name: Option<&'static str>,
        distribution: &'static str,
        parameters: Vec<PresetParameter>,
    },
    Compute {
        id: u32,
        position: [f32; 2],
        operation: Operation,
        parameters: Vec<PresetParameter>,
    },
    Vector {
        id: u32,
        position: [f32; 2],
        elements: VectorElements,
        name: Option<&'static str>,
    },
    Integer {
        id: u32,
        position: [f32; 2],
        value: i64,
        name: Option<&'static str>,
    },
    Scalar {
        id: u32,
        position: [f32; 2],
        value: f64,
        name: Option<&'static str>,
    },
}

impl PresetNode {
    fn id(&self) -> u32 {
        match self {
            Self::Random { id, .. }
            | Self::Compute { id, .. }
            | Self::Integer { id, .. }
            | Self::Scalar { id, .. }
            | Self::Vector { id, .. } => *id,
        }
    }

    fn position(&self) -> [f32; 2] {
        match self {
            Self::Random { position, .. }
            | Self::Compute { position, .. }
            | Self::Integer { position, .. }
            | Self::Scalar { position, .. }
            | Self::Vector { position, .. } => *position,
        }
    }

    fn parameters(&self) -> &[PresetParameter] {
        match self {
            Self::Random { parameters, .. } | Self::Compute { parameters, .. } => parameters,
            Self::Integer { .. } | Self::Scalar { .. } | Self::Vector { .. } => &[],
        }
    }
}

pub struct PresetParameter {
    pub name: &'static str,
    pub source: Option<u32>,
}

pub struct PresetPlate {
    pub id: u32,
    pub bounds: PresetBounds,
    pub dataset_id: &'static str,
    pub mapping: Vec<PresetMapping>,
}

pub struct PresetBounds {
    pub min: [f32; 2],
    pub max: [f32; 2],
}

pub struct PresetMapping {
    pub node: u32,
    pub column: &'static str,
}

#[derive(Event)]
pub struct OpenPresetMenu {
    pub pos: Vec2,
}

#[derive(Clone)]
enum PresetTarget {
    Preset(String),
    CoinTutorial,
    LogisticConstruction,
    MixtureDebugging,
    Clear,
}

#[derive(Component)]
struct PresetMenuItem(PresetTarget);

#[derive(Component)]
struct PresetConfirmation(PresetTarget);

#[derive(Component)]
enum ConfirmationChoice {
    Confirm,
    Cancel,
}

#[derive(Event)]
pub struct RequestPresetConfirmation {
    target: PresetTarget,
    pos: Vec2,
}

#[derive(Event)]
pub struct LoadPreset(PresetTarget);

impl LoadPreset {
    pub(crate) fn mixture_debugging() -> Self {
        Self(PresetTarget::MixtureDebugging)
    }
    pub(crate) fn coin_tutorial() -> Self {
        Self(PresetTarget::CoinTutorial)
    }
    pub(crate) fn logistic_construction() -> Self {
        Self(PresetTarget::LogisticConstruction)
    }
}

impl RequestPresetConfirmation {
    pub(crate) fn mixture_debugging() -> Self {
        Self {
            target: PresetTarget::MixtureDebugging,
            pos: Vec2::new(SIDEBAR_WIDTH + 16., 100.),
        }
    }
    pub(crate) fn logistic_construction() -> Self {
        Self {
            target: PresetTarget::LogisticConstruction,
            pos: Vec2::new(SIDEBAR_WIDTH + 16., 100.),
        }
    }
    pub(crate) fn coin_tutorial() -> Self {
        Self {
            target: PresetTarget::CoinTutorial,
            pos: Vec2::new(SIDEBAR_WIDTH + 16., 100.),
        }
    }
}

fn logistic_construction_preset() -> GraphPreset {
    GraphPreset {
        id: "logistic_construction",
        title: "Regression construction",
        description: "Component inspection data and observed predictor; construct the regression model.",
        study_condition: Some("construction"),
        nodes: vec![PresetNode::Scalar {
            id: 1,
            position: [-80., 40.],
            value: 0.,
            name: Some("temp"),
        }],
        plates: vec![PresetPlate {
            id: 100,
            bounds: PresetBounds {
                min: [-200., -180.],
                max: [500., 180.],
            },
            dataset_id: "component_failures.csv",
            mapping: vec![PresetMapping {
                node: 1,
                column: "temperature_c",
            }],
        }],
    }
}

fn coin_tutorial_preset() -> GraphPreset {
    GraphPreset {
        id: "coin_tutorial",
        title: "Coin-flip tutorial",
        description: "Beta(2,2) prior with observed coin flips modeled as Binomial(1,p).",
        study_condition: Some("tutorial"),
        nodes: vec![
            PresetNode::Scalar {
                id: 1,
                position: [-230., 160.],
                value: 2.,
                name: None,
            },
            PresetNode::Integer {
                id: 2,
                position: [20., 160.],
                value: 1,
                name: None,
            },
            PresetNode::Random {
                id: 3,
                position: [-130., 40.],
                name: Some("p"),
                distribution: "Beta",
                parameters: vec![
                    PresetParameter {
                        name: "alpha",
                        source: Some(1),
                    },
                    PresetParameter {
                        name: "beta",
                        source: Some(1),
                    },
                ],
            },
            PresetNode::Random {
                id: 5,
                position: [60., -130.],
                name: Some("n"),
                distribution: "Binomial",
                parameters: vec![
                    PresetParameter {
                        name: "trials",
                        source: Some(2),
                    },
                    PresetParameter {
                        name: "probability",
                        source: Some(3),
                    },
                ],
            },
        ],
        plates: vec![PresetPlate {
            id: 50,
            bounds: PresetBounds {
                min: [-30., -200.],
                max: [160., -70.],
            },
            dataset_id: "coin_flips.csv",
            mapping: vec![PresetMapping {
                node: 5,
                column: "flip",
            }],
        }],
    }
}

pub fn on_open_preset_menu(
    event: On<OpenPresetMenu>,
    mut commands: Commands,
    access: Option<Res<TaskAccess>>,
) {
    if access.as_deref() != Some(&TaskAccess::Full) {
        return;
    }
    commands.trigger(CloseContextMenus);
    let menu = commands
        .spawn((
            Name::new("preset selector"),
            crate::sidebar::dropdown::panel(event.pos),
        ))
        .observe(crate::sidebar::scroll::scroll_panel)
        .observe(on_choose_preset)
        .id();

    commands.entity(menu).with_children(|parent| {
        for preset in bundled_presets() {
            parent.spawn((
                PresetMenuItem(PresetTarget::Preset(preset.id.to_string())),
                menu_item(preset.title),
            ));
        }
        parent.spawn((
            PresetMenuItem(PresetTarget::Clear),
            menu_item("Clear canvas"),
        ));
    });
}

fn on_choose_preset(
    mut event: On<Pointer<Press>>,
    mut commands: Commands,
    choices: Query<&PresetMenuItem>,
) {
    let Ok(choice) = choices.get(event.original_event_target()) else {
        return;
    };
    event.propagate(false);
    commands.trigger(CloseContextMenus);
    commands.trigger(RequestPresetConfirmation {
        target: choice.0.clone(),
        pos: event.pointer_location.position,
    });
}

pub fn on_request_preset_confirmation(
    event: On<RequestPresetConfirmation>,
    mut commands: Commands,
) {
    let (prompt, action) = match &event.target {
        PresetTarget::Preset(id) => {
            let title = bundled_presets()
                .into_iter()
                .find(|preset| preset.id == id)
                .map(|preset| preset.title)
                .unwrap_or("this preset");
            (format!("Replace graph with {title}?"), "Load")
        }
        PresetTarget::Clear => ("Clear the current graph?".to_string(), "Clear"),
        PresetTarget::CoinTutorial => (
            "Replace graph with the coin-flip tutorial?".to_string(),
            "Open task",
        ),
        PresetTarget::LogisticConstruction => (
            "Replace graph with the regression construction task?".to_string(),
            "Open task",
        ),
        PresetTarget::MixtureDebugging => (
            "Replace graph with the mixture debugging task?".to_string(),
            "Open task",
        ),
    };
    let menu = commands
        .spawn((
            Name::new("preset confirmation"),
            PresetConfirmation(event.target.clone()),
            ContextMenu,
            ZIndex(1000),
            Node {
                position_type: PositionType::Absolute,
                left: px(event.pos.x),
                top: px(event.pos.y),
                flex_direction: FlexDirection::Column,
                border_radius: BorderRadius::all(px(4)),
                padding: px(5).all(),
                ..default()
            },
            BorderColor::all(Color::BLACK),
            BackgroundColor(Color::BLACK),
        ))
        .observe(on_confirm_preset)
        .id();
    commands.entity(menu).with_children(|parent| {
        parent.spawn((
            Pickable::IGNORE,
            Text::new(prompt),
            text_font(),
            TextColor(Color::WHITE),
            Node {
                padding: px(5).all(),
                ..default()
            },
        ));
        parent.spawn((ConfirmationChoice::Confirm, menu_item(action)));
        parent.spawn((ConfirmationChoice::Cancel, menu_item("Cancel")));
    });
}

fn on_confirm_preset(
    mut event: On<Pointer<Press>>,
    mut commands: Commands,
    choices: Query<&ConfirmationChoice>,
    confirmations: Query<&PresetConfirmation>,
) {
    let Ok(choice) = choices.get(event.original_event_target()) else {
        return;
    };
    event.propagate(false);
    let Ok(confirmation) = confirmations.get(event.event_target()) else {
        return;
    };
    let target = confirmation.0.clone();
    commands.trigger(CloseContextMenus);
    if matches!(choice, ConfirmationChoice::Confirm) {
        commands.trigger(LoadPreset(target));
    }
}

fn menu_item(text: &str) -> impl Bundle {
    crate::sidebar::dropdown::item(text)
}

#[allow(clippy::too_many_arguments)]
pub fn on_load_preset(
    event: On<LoadPreset>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    datasets: Res<Datasets>,
    graph_nodes: Query<Entity, With<GraphNode>>,
    links: Query<Entity, With<GraphLink>>,
    reduced_links: Query<Entity, With<ReducedViewLink>>,
    drafts: Query<Entity, With<PlateDraft>>,
    local_sidebars: Query<Entity, With<LocalSidebar>>,
    histogram_panels: Query<Entity, With<InferenceHistogramPanel>>,
    error_toasts: Query<Entity, With<ErrorToastBox>>,
    inference_job: Option<Res<InferenceJob>>,
    access: Option<Res<TaskAccess>>,
) {
    let task_access = match event.0 {
        PresetTarget::CoinTutorial => Some(TaskAccess::CoinTutorial),
        PresetTarget::LogisticConstruction => Some(TaskAccess::LogisticConstruction),
        PresetTarget::MixtureDebugging => Some(TaskAccess::MixtureDebugging),
        _ => None,
    };
    if task_access.is_none() && access.as_deref() != Some(&TaskAccess::Full) {
        return;
    }
    if let Some(job) = inference_job {
        job.control.discard_result.store(true, Ordering::Relaxed);
        job.control.cancel_requested.store(true, Ordering::Relaxed);
    }
    let preset = match &event.0 {
        PresetTarget::Preset(id) => {
            let Some(preset) = bundled_presets().into_iter().find(|preset| preset.id == id) else {
                commands.trigger(ErrorToast {
                    text: format!("Preset '{id}' is no longer available."),
                    color: ERR_COLOR,
                });
                return;
            };
            if let Err(error) = validate_preset(&preset, &datasets) {
                commands.trigger(ErrorToast {
                    text: format!("Could not load preset '{}': {error}", preset.title),
                    color: ERR_COLOR,
                });
                return;
            }
            Some(preset)
        }
        PresetTarget::CoinTutorial
        | PresetTarget::LogisticConstruction
        | PresetTarget::MixtureDebugging => {
            let preset = match event.0 {
                PresetTarget::CoinTutorial => coin_tutorial_preset(),
                PresetTarget::LogisticConstruction => logistic_construction_preset(),
                _ => super::mixture_debugging_preset(),
            };
            if let Err(error) = validate_preset(&preset, &datasets) {
                commands.trigger(ErrorToast {
                    text: format!("Could not open {}: {error}", preset.title),
                    color: ERR_COLOR,
                });
                return;
            }
            Some(preset)
        }
        PresetTarget::Clear => None,
    };

    clear_editable_graph(
        &mut commands,
        &graph_nodes,
        &links,
        &reduced_links,
        &drafts,
        &local_sidebars,
        &histogram_panels,
        &error_toasts,
    );

    if let Some(task_access) = task_access {
        commands.insert_resource(task_access);
        // Previous task datasets must not be recoverable through undo/redo.
        commands.insert_resource(crate::ui::history::History::default());
        commands.insert_resource(crate::ui::history::HistoryRequest::default());
    }

    if let Some(preset) = preset {
        let bounds = preset_view_bounds(&preset);
        spawn_preset(
            &preset,
            &mut commands,
            &mut meshes,
            &mut materials,
            &datasets,
        );
        commands.queue(move |world: &mut World| {
            let _ = world.run_system_cached_with(frame_loaded_preset, bounds);
        });
        println!(
            "Loaded preset '{}' ({}) — {} [study condition: {}]",
            preset.title,
            preset.id,
            preset.description,
            preset.study_condition.unwrap_or("none"),
        );
    } else {
        println!("Cleared graph");
    }
    commands.trigger(ReloadSidebar);
}

fn preset_view_bounds(preset: &GraphPreset) -> (Vec2, Vec2) {
    let mut min = Vec2::splat(f32::INFINITY);
    let mut max = Vec2::splat(f32::NEG_INFINITY);
    for node in &preset.nodes {
        let mut extent = Vec2::splat(50.);
        if let PresetNode::Random { name, id, .. } = node {
            let label = name.map(str::to_string).unwrap_or_else(|| id.to_string());
            extent.x = extent
                .x
                .max(RANDOM_NODE_RAD + random_node_straight_length(&label) / 2. + 10.);
        }
        let position = Vec2::from_array(node.position());
        min = min.min(position - extent);
        max = max.max(position + extent);
    }
    for plate in &preset.plates {
        let bounds = preset_bounds(plate);
        min = min.min(bounds.min);
        max = max.max(bounds.max);
    }
    (min, max)
}

fn frame_loaded_preset(
    In((min, max)): In<(Vec2, Vec2)>,
    windows: Query<&Window>,
    mut cameras: Query<(&mut Projection, &mut Transform), With<Camera2d>>,
) {
    let (Ok(window), Ok((mut projection, mut transform))) =
        (windows.single(), cameras.single_mut())
    else {
        return;
    };
    if min.is_finite()
        && max.is_finite()
        && let Projection::Orthographic(projection) = &mut *projection
    {
        crate::ui::editor::fit_model(
            projection,
            &mut transform,
            min,
            max,
            Vec2::new(window.width(), window.height()),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn clear_editable_graph(
    commands: &mut Commands,
    graph_nodes: &Query<Entity, With<GraphNode>>,
    links: &Query<Entity, With<GraphLink>>,
    reduced_links: &Query<Entity, With<ReducedViewLink>>,
    drafts: &Query<Entity, With<PlateDraft>>,
    local_sidebars: &Query<Entity, With<LocalSidebar>>,
    histogram_panels: &Query<Entity, With<InferenceHistogramPanel>>,
    error_toasts: &Query<Entity, With<ErrorToastBox>>,
) {
    let mut entities = HashSet::new();
    entities.extend(graph_nodes.iter());
    entities.extend(links.iter());
    entities.extend(reduced_links.iter());
    entities.extend(drafts.iter());
    entities.extend(local_sidebars.iter());
    entities.extend(histogram_panels.iter());
    entities.extend(error_toasts.iter());
    for entity in entities {
        commands.entity(entity).despawn();
    }
    commands.remove_resource::<GraphIRResource>();
    commands.remove_resource::<InferenceResultResource>();
    commands.remove_resource::<InferenceStatusResource>();
    commands.remove_resource::<SampleSelections>();
    commands.remove_resource::<PlateIndexSelections>();
    commands.trigger(SetInferenceControlsEnabled(false));
    commands.trigger(CloseHistogramPanel);
}

fn validate_preset(preset: &GraphPreset, datasets: &Datasets) -> Result<(), String> {
    let mut ids = HashSet::new();
    for node in &preset.nodes {
        if !ids.insert(node.id()) {
            return Err(format!("duplicate graph ID {}", node.id()));
        }
        let [x, y] = node.position();
        if !x.is_finite() || !y.is_finite() {
            return Err(format!("node {} has a non-finite position", node.id()));
        }
        if let PresetNode::Scalar { value, .. } = node
            && !value.is_finite()
        {
            return Err(format!("node {} has a non-finite scalar value", node.id()));
        }
    }
    for node in &preset.nodes {
        if let PresetNode::Integer { value, .. } = node {
            if value.unsigned_abs() > 9_007_199_254_740_991 {
                return Err("integer constant exceeds exact display range".into());
            }
        }
        if let PresetNode::Vector { elements, .. } = node {
            elements
                .value()
                .validate()
                .map_err(|error| format!("node {}: {error}", node.id()))?;
        }
    }
    for plate in &preset.plates {
        if !ids.insert(plate.id) {
            return Err(format!("duplicate graph ID {}", plate.id));
        }
        let bounds = preset_bounds(plate);
        if !bounds.min.is_finite() || !bounds.max.is_finite() || !bounds.is_substantial() {
            return Err(format!("plate {} has invalid bounds", plate.id));
        }
        if plate.dataset_id != NO_DATASET
            && !datasets
                .datasets
                .iter()
                .any(|dataset| dataset.name == plate.dataset_id)
        {
            return Err(format!("dataset '{}' was not found", plate.dataset_id));
        }
        for mapping in &plate.mapping {
            if !preset.nodes.iter().any(|node| node.id() == mapping.node) {
                return Err(format!(
                    "plate {} maps missing node {}",
                    plate.id, mapping.node
                ));
            }
        }
    }
    for node in &preset.nodes {
        for parameter in node.parameters() {
            if let Some(source) = parameter.source
                && !preset.nodes.iter().any(|node| node.id() == source)
            {
                return Err(format!(
                    "node {} references missing node {source}",
                    node.id()
                ));
            }
        }
    }
    Ok(())
}

fn spawn_preset(
    preset: &GraphPreset,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
    datasets: &Datasets,
) {
    let mut entities = HashMap::new();
    let mut positions = HashMap::new();
    let mut endpoint_shapes = HashMap::new();

    // Pass one: create every node, independent of dependency order.
    for node in &preset.nodes {
        let [x, y] = node.position();
        let position = Vec3::new(x, y, 1.0);
        let entity = match node {
            PresetNode::Random {
                id,
                name,
                distribution,
                ..
            } => spawn_random(
                commands,
                position,
                *id,
                RandomNode {
                    name: name.map(str::to_string),
                    dist_type: (*distribution).to_string(),
                    params: Vec::new(),
                },
                meshes,
                materials,
            ),
            PresetNode::Compute { id, operation, .. } => spawn_compute(
                commands,
                position,
                *id,
                ComputeNode {
                    operation: *operation,
                    params: Vec::new(),
                },
                meshes,
                materials,
            ),
            PresetNode::Vector {
                id, elements, name, ..
            } => spawn_vector(
                commands,
                position,
                *id,
                VectorNode {
                    elements: elements.clone(),
                    name: name.map(str::to_string),
                },
                meshes,
                materials,
            ),
            PresetNode::Integer {
                id, value, name, ..
            } => {
                let entity = spawn_scalar(
                    commands,
                    position,
                    *id,
                    ScalarNode {
                        val: *value as f64,
                        name: name.map(str::to_string),
                    },
                    meshes,
                    materials,
                );
                commands.entity(entity).insert(IntegerScalar);
                entity
            }
            PresetNode::Scalar {
                id, value, name, ..
            } => spawn_scalar(
                commands,
                position,
                *id,
                ScalarNode {
                    val: *value,
                    name: name.map(str::to_string),
                },
                meshes,
                materials,
            ),
        };
        entities.insert(node.id(), entity);
        positions.insert(entity, position);
        endpoint_shapes.insert(
            entity,
            match node {
                PresetNode::Random { id, name, .. } => {
                    let label = name.map(str::to_string).unwrap_or_else(|| id.to_string());
                    EndpointShape::horizontal_capsule(
                        RANDOM_NODE_RAD,
                        random_node_straight_length(&label),
                    )
                }
                PresetNode::Compute { .. } => EndpointShape::circle(COMPUTE_NODE_RAD),
                PresetNode::Integer { .. }
                | PresetNode::Scalar { .. }
                | PresetNode::Vector { .. } => EndpointShape::circle(SCALAR_NODE_RAD),
            },
        );
    }

    // Pass two: resolve stable IDs into entity-valued parameters and links.
    let mut link_pairs = HashSet::new();
    for node in &preset.nodes {
        let target = entities[&node.id()];
        let params = node
            .parameters()
            .iter()
            .map(|parameter| {
                let source = parameter.source.map(|id| entities[&id]);
                if let Some(source) = source {
                    link_pairs.insert((source, target));
                }
                ParamValue(parameter.name, source)
            })
            .collect::<Vec<_>>();
        match node {
            PresetNode::Random { .. } => {
                commands
                    .entity(target)
                    .entry::<RandomNode>()
                    .and_modify(move |mut random| {
                        random.params = params;
                    });
            }
            PresetNode::Compute { .. } => {
                commands
                    .entity(target)
                    .entry::<ComputeNode>()
                    .and_modify(move |mut compute| {
                        compute.params = params;
                    });
            }
            PresetNode::Integer { .. } | PresetNode::Scalar { .. } | PresetNode::Vector { .. } => {}
        }
    }
    for (from, to) in link_pairs {
        spawn_finished_link(
            commands,
            from,
            to,
            positions[&from],
            positions[&to],
            endpoint_shapes[&from],
            endpoint_shapes[&to],
            meshes,
            materials,
        );
    }
    for plate in &preset.plates {
        load_plate(plate, commands, meshes, materials, datasets, &entities);
    }
}

fn operation_variant(operation: &Operation) -> String {
    format!("{operation:?}")
}

fn load_plate(
    preset: &PresetPlate,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ColorMaterial>,
    datasets: &Datasets,
    entities: &HashMap<u32, Entity>,
) {
    let bounds = preset_bounds(preset);
    let data = datasets
        .datasets
        .iter()
        .find(|dataset| dataset.name == preset.dataset_id)
        .cloned()
        .unwrap_or_else(|| Dataset {
            name: NO_DATASET.to_string(),
            n: 10,
            data: HashMap::new(),
        });
    let mapping = preset
        .mapping
        .iter()
        .map(|mapping| (entities[&mapping.node], mapping.column.to_string()))
        .collect();
    spawn_completed_plate(
        commands,
        preset.id,
        Plate {
            origin: bounds.center(),
            bounds,
            data,
            mapping,
        },
        meshes,
        materials,
    );
}

fn preset_bounds(plate: &PresetPlate) -> PlateBounds {
    PlateBounds::from_points(
        Vec2::from_array(plate.bounds.min),
        Vec2::from_array(plate.bounds.max),
    )
}

pub fn print_graph_preset(
    random_nodes: &Query<(Entity, &RandomNode), (Without<ComputeNode>, Without<ScalarNode>)>,
    compute_nodes: &Query<(Entity, &ComputeNode), (Without<RandomNode>, Without<ScalarNode>)>,
    scalar_nodes: &Query<
        (Entity, &ScalarNode, Has<IntegerScalar>),
        (Without<RandomNode>, Without<ComputeNode>),
    >,
    vector_nodes: &Query<(Entity, &VectorNode)>,
    node_ids: &Query<(Entity, &GraphNode)>,
    node_positions: &Query<(&GraphNode, &Transform), Without<Plate>>,
    plates: &Query<(&GraphNode, &Plate)>,
) {
    let entity_ids = node_ids
        .iter()
        .map(|(entity, id)| (entity, id.0))
        .collect::<HashMap<_, _>>();
    let positions = node_positions
        .iter()
        .map(|(id, transform)| (id.0, transform.translation.truncate()))
        .collect::<HashMap<_, _>>();
    let parameter_text = |params: &[ParamValue]| {
        params
            .iter()
            .map(|parameter| {
                let source = parameter
                    .1
                    .and_then(|entity| entity_ids.get(&entity).copied());
                format!(
                    "PresetParameter {{ name: {:?}, source: {:?} }}",
                    parameter.0, source
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut nodes = Vec::new();
    for (entity, random) in random_nodes {
        let Some(&id) = entity_ids.get(&entity) else {
            continue;
        };
        let position = positions.get(&id).copied().unwrap_or(Vec2::ZERO);
        nodes.push((id, format!(
            "        PresetNode::Random {{ id: {id}, position: [{:?}, {:?}], name: {:?}, distribution: {:?}, parameters: vec![{}] }}",
            position.x, position.y, random.name.as_deref(), random.dist_type, parameter_text(&random.params)
        )));
    }
    for (entity, compute) in compute_nodes {
        let Some(&id) = entity_ids.get(&entity) else {
            continue;
        };
        let position = positions.get(&id).copied().unwrap_or(Vec2::ZERO);
        nodes.push((id, format!(
            "        PresetNode::Compute {{ id: {id}, position: [{:?}, {:?}], operation: Operation::{}, parameters: vec![{}] }}",
            position.x, position.y, operation_variant(&compute.operation), parameter_text(&compute.params)
        )));
    }
    for (entity, scalar, integer) in scalar_nodes {
        let Some(&id) = entity_ids.get(&entity) else {
            continue;
        };
        let position = positions.get(&id).copied().unwrap_or(Vec2::ZERO);
        if integer {
            nodes.push((id,format!("        PresetNode::Integer {{ id: {id}, position: [{:?}, {:?}], value: {}, name: {:?} }}",position.x,position.y,scalar.val as i64,scalar.name.as_deref())));
            continue;
        }
        nodes.push((
            id,
            format!(
                "        PresetNode::Scalar {{ id: {id}, position: [{:?}, {:?}], value: {:?}, name: {:?} }}",
                position.x, position.y, scalar.val, scalar.name.as_deref()
            ),
        ));
    }
    for (entity, vector) in vector_nodes {
        let Some(&id) = entity_ids.get(&entity) else {
            continue;
        };
        let position = positions.get(&id).copied().unwrap_or(Vec2::ZERO);
        let elements = match &vector.elements {
            VectorElements::Real(values) => format!("VectorElements::Real(vec!{values:?})"),
            VectorElements::Integer(values) => format!("VectorElements::Integer(vec!{values:?})"),
        };
        nodes.push((id, format!(
            "        PresetNode::Vector {{ id: {id}, position: [{:?}, {:?}], elements: {elements}, name: {:?} }}",
            position.x, position.y, vector.name.as_deref()
        )));
    }
    nodes.sort_by_key(|(id, _)| *id);

    let mut plate_text = plates.iter().map(|(id, plate)| {
        let mut mapping = plate.mapping.iter().filter_map(|(entity, column)| {
            entity_ids.get(entity).map(|node| (*node, format!("PresetMapping {{ node: {node}, column: {column:?} }}")))
        }).collect::<Vec<_>>();
        mapping.sort_by_key(|(id, _)| *id);
        (id.0, format!(
            "        PresetPlate {{ id: {}, bounds: PresetBounds {{ min: [{:?}, {:?}], max: [{:?}, {:?}] }}, dataset_id: {:?}, mapping: vec![{}] }}",
            id.0, plate.bounds.min.x, plate.bounds.min.y, plate.bounds.max.x, plate.bounds.max.y,
            plate.data.name, mapping.into_iter().map(|(_, text)| text).collect::<Vec<_>>().join(", ")
        ))
    }).collect::<Vec<_>>();
    plate_text.sort_by_key(|(id, _)| *id);

    println!(
        "Copy into bundled_presets():\nGraphPreset {{\n    id: \"replace_me\",\n    title: \"Replace me\",\n    description: \"Replace me\",\n    study_condition: None,\n    nodes: vec![\n{}\n    ],\n    plates: vec![\n{}\n    ],\n}},",
        nodes
            .into_iter()
            .map(|(_, text)| text)
            .collect::<Vec<_>>()
            .join(",\n"),
        plate_text
            .into_iter()
            .map(|(_, text)| text)
            .collect::<Vec<_>>()
            .join(",\n"),
    );
}

#[cfg(test)]
#[path = "tests/load_preset.rs"]
mod vector_tests;
