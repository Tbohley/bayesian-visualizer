//! Semantic sidebar edits retain their target and value while a dialog is open.
use super::*;

#[derive(Clone)]
pub(crate) enum SidebarEdit {
    Operation(Entity, Operation),
    Distribution(Entity, String),
    Parameter(Entity, usize, Entity),
    Dataset(Entity, String),
    Mapping(Entity, Entity, String),
    Scalar(Entity, f64),
    PlateSize(Entity, usize),
}

impl Command for SidebarEdit {
    type Out = ();
    fn apply(self, world: &mut World) {
        let mut label = None;
        match self {
            Self::Operation(entity, operation) => {
                if let Some(mut node) = world.get_mut::<ComputeNode>(entity) {
                    node.operation = operation;
                    let old = node.params.clone();
                    let mut params = compute_params(&operation);
                    if matches!(operation, Operation::Collect | Operation::Multiplex) {
                        let connected_slots = old
                            .iter()
                            .rposition(|param| param.1.is_some())
                            .map_or(0, |index| index + 1);
                        while params.len() < connected_slots {
                            params.push(ParamValue(
                                if operation == Operation::Collect {
                                    "element"
                                } else {
                                    "class"
                                },
                                None,
                            ));
                        }
                    }
                    node.params = preserve_inputs(params, &old);
                    label = Some((entity, operation.symbol().to_string(), true));
                }
            }
            Self::Distribution(entity, distribution) => {
                if let Some(params) = distribution_params().get(&distribution) {
                    if let Some(mut node) = world.get_mut::<RandomNode>(entity) {
                        node.dist_type = distribution;
                        node.params = preserve_inputs(params.clone(), &node.params);
                    }
                }
            }
            Self::Parameter(entity, index, source) => {
                if let Some(mut node) = world.get_mut::<RandomNode>(entity) {
                    if let Some(param) = node.params.get_mut(index) {
                        param.1 = Some(source);
                    }
                } else if let Some(mut node) = world.get_mut::<ComputeNode>(entity) {
                    if let Some(param) = node.params.get_mut(index) {
                        param.1 = Some(source);
                    }
                }
            }
            Self::Dataset(entity, name) => {
                if !world
                    .get_resource::<super::task_access::TaskAccess>()
                    .copied()
                    .unwrap_or_default()
                    .allows_dataset(&name)
                {
                    return;
                }
                let dataset = world
                    .get_resource::<Datasets>()
                    .and_then(|data| data.datasets.iter().find(|d| d.name == name))
                    .cloned();
                if let Some(mut plate) = world.get_mut::<Plate>(entity) {
                    if name == "No dataset" {
                        plate.data.name = name;
                        plate.data.data.clear();
                    } else if let Some(dataset) = dataset {
                        plate.data = dataset;
                    } else {
                        return;
                    }
                    for mapping in plate.mapping.values_mut() {
                        *mapping = "unobserved".into();
                    }
                }
            }
            Self::Mapping(plate, node, column) => {
                if let Some(mut plate) = world.get_mut::<Plate>(plate) {
                    plate.mapping.insert(node, column);
                }
            }
            Self::Scalar(entity, value) => {
                if let Some(mut node) = world.get_mut::<ScalarNode>(entity) {
                    node.val = value;
                    label = Some((
                        entity,
                        node.name.clone().unwrap_or_else(|| format!("{value:.1}")),
                        false,
                    ));
                }
            }
            Self::PlateSize(entity, n) => {
                if let Some(mut plate) = world.get_mut::<Plate>(entity) {
                    plate.data.n = n;
                }
            }
        }
        if let Some((entity, text, compute)) = label {
            // Use the same label construction as immediate edits.
            let _ = world.run_system_cached_with(update_label, (entity, text, compute));
        }
        world.trigger(CloseContextMenus);
        world.trigger(ReloadSidebar);
    }
}

fn update_label(
    In((entity, text, compute)): In<(Entity, String, bool)>,
    mut commands: Commands,
    labels: Query<(Entity, &NodeLabel, &ChildOf)>,
) {
    if compute {
        replace_node_label(&mut commands, entity, text, &labels);
    } else {
        replace_scalar_label(&mut commands, entity, text, &labels);
    }
}

fn preserve_inputs(mut new: Vec<ParamValue>, old: &[ParamValue]) -> Vec<ParamValue> {
    for (index, param) in new.iter_mut().enumerate() {
        param.1 = old.get(index).and_then(|old| old.1);
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changing_types_preserves_inputs_by_position_and_uses_new_parameter_names() {
        let mut world = World::new();
        let first = world.spawn_empty().id();
        let second = world.spawn_empty().id();
        let arithmetic = world
            .spawn(ComputeNode {
                operation: Operation::Add,
                params: vec![
                    ParamValue("first", Some(first)),
                    ParamValue("second", Some(second)),
                ],
            })
            .id();
        SidebarEdit::Operation(arithmetic, Operation::Divide).apply(&mut world);
        let node = world.get::<ComputeNode>(arithmetic).unwrap();
        assert_eq!(node.params[0].0, "dividend");
        assert_eq!(
            node.params.iter().map(|p| p.1).collect::<Vec<_>>(),
            vec![Some(first), Some(second)]
        );
        let random = world
            .spawn(RandomNode {
                dist_type: "Normal".into(),
                name: None,
                params: vec![
                    ParamValue("mean", Some(first)),
                    ParamValue("std_dev", Some(second)),
                ],
            })
            .id();
        SidebarEdit::Distribution(random, "Gamma".into()).apply(&mut world);
        let node = world.get::<RandomNode>(random).unwrap();
        assert_eq!(node.params[0].0, "shape");
        assert_eq!(node.params[1].0, "rate");
        assert_eq!(
            node.params.iter().map(|p| p.1).collect::<Vec<_>>(),
            vec![Some(first), Some(second)]
        );
    }
}
