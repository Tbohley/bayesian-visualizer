//! A categorical selector followed by one branch slot for every class.
use super::*;
use crate::bayesian_core::ValueType;
use crate::{graph::Selected, sidebar::ReloadSidebar};
use std::collections::HashMap;

/// Infer editor value shapes without requiring a complete or acyclic graph.
/// Compilation performs the authoritative type and categorical support checks.
pub fn sync_multiplex_inputs(
    mut computes: Query<(Entity, &mut ComputeNode, Has<Selected>)>,
    randoms: Query<(Entity, &RandomNode)>,
    scalars: Query<(Entity, Has<IntegerScalar>), With<ScalarNode>>,
    vectors: Query<(Entity, &VectorNode)>,
    mut commands: Commands,
) {
    if !computes
        .iter()
        .any(|(_, compute, _)| compute.operation == Operation::Multiplex)
    {
        return;
    }
    let mut types = HashMap::new();
    for (entity, integer) in &scalars {
        types.insert(
            entity,
            if integer {
                ValueType::INTEGER
            } else {
                ValueType::REAL
            },
        );
    }
    for (entity, vector) in &vectors {
        types.insert(
            entity,
            ValueType::Vector {
                element: vector.elements.element_type(),
                length: vector.elements.len(),
            },
        );
    }
    for (entity, random) in &randoms {
        types.insert(
            entity,
            if matches!(random.dist_type.as_str(), "Categorical" | "Binomial") {
                ValueType::INTEGER
            } else {
                ValueType::REAL
            },
        );
    }
    // Each pass resolves at least one additional layer or terminates. Cycles
    // and unfinished parameters remain unresolved, without recursing forever.
    loop {
        let mut progress = false;
        for (entity, compute, _) in &computes {
            if types.contains_key(&entity) {
                continue;
            }
            let inputs = compute
                .params
                .iter()
                .map(|param| param.1.and_then(|source| types.get(&source).copied()))
                .collect::<Option<Vec<_>>>();
            if let Some(output) =
                inputs.and_then(|inputs| compute.operation.output_type(&inputs).ok())
            {
                types.insert(entity, output);
                progress = true;
            }
        }
        if !progress {
            break;
        }
    }
    for (_, mut compute, selected) in &mut computes {
        if compute.operation != Operation::Multiplex {
            continue;
        }
        let classes = compute
            .params
            .first()
            .and_then(|p| p.1)
            .and_then(|selector| randoms.get(selector).ok())
            .filter(|(_, random)| random.dist_type == "Categorical")
            .and_then(|(_, random)| random.params.first().and_then(|p| p.1))
            .and_then(|probabilities| types.get(&probabilities))
            .and_then(|ty| match ty {
                ValueType::Vector { length, .. } => Some(*length),
                _ => None,
            });
        let Some(classes) = classes else {
            continue;
        };
        if compute.params.len() != classes + 1 {
            compute
                .params
                .resize(classes + 1, ParamValue("class", None));
            if selected {
                commands.trigger(ReloadSidebar);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_slots_follow_computed_probability_length_and_preserve_mappings() {
        let mut app = App::new();
        app.add_systems(Update, sync_multiplex_inputs);
        let scalar = app
            .world_mut()
            .spawn(ScalarNode {
                val: 1.,
                name: None,
            })
            .id();
        let weights = app
            .world_mut()
            .spawn(ComputeNode {
                operation: Operation::Collect,
                params: vec![ParamValue("element", Some(scalar)); 3],
            })
            .id();
        let selector = app
            .world_mut()
            .spawn(RandomNode {
                name: None,
                dist_type: "Categorical".into(),
                params: vec![ParamValue("probabilities", Some(weights))],
            })
            .id();
        let mux = app
            .world_mut()
            .spawn(ComputeNode {
                operation: Operation::Multiplex,
                params: vec![ParamValue("selector", Some(selector))],
            })
            .id();
        app.update();
        assert_eq!(app.world().get::<ComputeNode>(mux).unwrap().params.len(), 4);
        app.world_mut().get_mut::<ComputeNode>(mux).unwrap().params[1].1 = Some(scalar);
        app.world_mut()
            .get_mut::<ComputeNode>(weights)
            .unwrap()
            .params
            .pop();
        app.update();
        let node = app.world().get::<ComputeNode>(mux).unwrap();
        assert_eq!(node.params.len(), 3);
        assert_eq!(node.params[1].1, Some(scalar));
        app.world_mut()
            .get_mut::<ComputeNode>(weights)
            .unwrap()
            .params
            .push(ParamValue("element", Some(scalar)));
        app.update();
        let node = app.world().get::<ComputeNode>(mux).unwrap();
        assert_eq!(node.params.len(), 4);
        assert_eq!(node.params[1].1, Some(scalar));
        assert!(node.params[3].1.is_none());
    }
}
