use super::*;
use crate::bayesian_core::{ScalarType, Value, ValueType, graph_checks::ModelResult};
use crate::bevy_to_fugue::TriggerCompilation;

#[test]
fn loading_a_vector_preset_preserves_links_types_and_plate_instances() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<ColorMaterial>>()
        .add_observer(crate::bevy_to_fugue::compilation::compile);
    let preset = GraphPreset {
        id: "vector",
        title: "Vector",
        description: "Vector test",
        study_condition: None,
        nodes: vec![
            PresetNode::Vector {
                id: 1,
                position: [25., 25.],
                elements: VectorElements::Integer(vec![2, 4]),
                name: Some("counts"),
            },
            PresetNode::Scalar {
                id: 2,
                position: [75., 25.],
                value: 2.,
                name: None,
            },
            PresetNode::Compute {
                id: 3,
                position: [50., 75.],
                operation: Operation::Divide,
                parameters: vec![
                    PresetParameter {
                        name: "dividend",
                        source: Some(1),
                    },
                    PresetParameter {
                        name: "divisor",
                        source: Some(2),
                    },
                ],
            },
        ],
        plates: vec![PresetPlate {
            id: 10,
            bounds: PresetBounds {
                min: [0., 0.],
                max: [100., 100.],
            },
            dataset_id: NO_DATASET,
            mapping: vec![],
        }],
    };
    let datasets = Datasets { datasets: vec![] };
    validate_preset(&preset, &datasets).unwrap();
    let mut meshes = app.world_mut().remove_resource::<Assets<Mesh>>().unwrap();
    let mut materials = app
        .world_mut()
        .remove_resource::<Assets<ColorMaterial>>()
        .unwrap();
    spawn_preset(
        &preset,
        &mut app.world_mut().commands(),
        &mut meshes,
        &mut materials,
        &datasets,
    );
    app.world_mut().insert_resource(meshes);
    app.world_mut().insert_resource(materials);
    app.world_mut().flush();
    let mut vectors = app.world_mut().query::<&VectorNode>();
    assert_eq!(
        vectors.single(app.world()).unwrap().name.as_deref(),
        Some("counts")
    );
    let mut links = app.world_mut().query::<&GraphLink>();
    assert_eq!(links.iter(app.world()).count(), 2);
    app.world_mut().trigger(TriggerCompilation);
    app.world_mut().flush();
    let compiled = &app.world().resource::<GraphIRResource>().0;
    assert_eq!(
        compiled.node_shapes()[&1].value_type,
        ValueType::Vector {
            element: ScalarType::Integer,
            length: 2
        }
    );
    assert_eq!(
        compiled.node_shapes()[&3].value_type,
        ValueType::Vector {
            element: ScalarType::Real,
            length: 2
        }
    );
    assert_eq!(compiled.node_shapes()[&3].plate_extents, vec![10]);
    assert_eq!(
        compiled.graph().ancestral_sample().unwrap()[&3],
        ModelResult::Plate(vec![
            ModelResult::Vector(Value::RealVector(
                vec![1., 2.].into()
            ));
            10
        ])
    );
}

#[test]
fn discrete_presets_load_compile_and_complete_inference() {
    for preset in crate::graph::discrete_presets() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<ColorMaterial>>()
            .add_observer(crate::bevy_to_fugue::compilation::compile);
        let datasets = Datasets {
            datasets: crate::graph::discrete_datasets(),
        };
        validate_preset(&preset, &datasets).unwrap();
        let mut meshes = app.world_mut().remove_resource::<Assets<Mesh>>().unwrap();
        let mut materials = app
            .world_mut()
            .remove_resource::<Assets<ColorMaterial>>()
            .unwrap();
        spawn_preset(
            &preset,
            &mut app.world_mut().commands(),
            &mut meshes,
            &mut materials,
            &datasets,
        );
        app.world_mut().insert_resource(meshes);
        app.world_mut().insert_resource(materials);
        app.world_mut().flush();
        app.world_mut().trigger(TriggerCompilation);
        app.world_mut().flush();
        let compiled = &app.world().resource::<GraphIRResource>().0;
        let result = compiled.run_inference(42, 6000, 1500).unwrap();
        assert_eq!(result.n_samples, 6000, "{}", preset.id);
        assert!(
            result
                .traces
                .iter()
                .all(|t| t.total_log_weight().is_finite())
        );
        if preset.id == "coin_binomial" {
            assert_eq!(compiled.graph().plates[&50].n, 10);
            assert_eq!(
                compiled.graph().plates[&50].data["flip"],
                vec![1., 0., 1., 1., 0., 1., 1., 0., 1., 1.]
            );
            assert_eq!(compiled.node_plate_path(5), Some(&[50][..]));
            assert!(matches!(
                compiled.graph().nodes[&1],
                crate::bayesian_core::NodeIR::Scalar { value: 2. }
            ));
            assert!(matches!(
                compiled.graph().nodes[&2],
                crate::bayesian_core::NodeIR::Constant {
                    value: Value::Integer(1)
                }
            ));
            let mean = result.samples_by_node[&3].iter().map(|d| d[0]).sum::<f64>() / 6000.;
            assert!(
                (mean - 9. / 14.).abs() < 0.045,
                "coin posterior mean {mean}"
            );
        } else {
            assert_eq!(result.node_extents[&13], vec![12]);
            let mean = result.samples_by_node[&3].iter().map(|d| d[0]).sum::<f64>() / 6000.;
            assert!((0.1..0.65).contains(&mean), "fault rate {mean}");
            let last = &result.samples_by_node[&13];
            let hot = last.iter().map(|d| d[4] + d[6] + d[8] + d[11]).sum::<f64>() / (6000. * 4.);
            let cool = last
                .iter()
                .map(|d| d[0] + d[1] + d[2] + d[3] + d[5] + d[7] + d[9] + d[10])
                .sum::<f64>()
                / (6000. * 8.);
            assert!(hot > 0.9 && cool < 0.15, "hot {hot}, cool {cool}");
        }
    }
}

#[test]
fn fugue_gaussian_mixture_observes_generated_values_and_keeps_classes_latent() {
    let preset = crate::constants::bundled_presets()
        .into_iter()
        .find(|preset| preset.id == "Fugue Gaussian Mixture")
        .unwrap();
    let dataset = Dataset::from_csv(
        "fugue_gaussian_mixture.csv",
        include_bytes!("../../../assets/data/fugue_gaussian_mixture.csv"),
    )
    .unwrap();
    assert_eq!(dataset.n, 200);
    assert!(dataset.data["x"].iter().all(|x| x.is_finite()));
    assert!(
        dataset.data["true_label"]
            .iter()
            .all(|label| *label == 0. || *label == 1.)
    );
    let datasets = Datasets {
        datasets: vec![dataset],
    };
    validate_preset(&preset, &datasets).unwrap();

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<ColorMaterial>>()
        .add_observer(crate::bevy_to_fugue::compilation::compile);
    let mut meshes = app.world_mut().remove_resource::<Assets<Mesh>>().unwrap();
    let mut materials = app
        .world_mut()
        .remove_resource::<Assets<ColorMaterial>>()
        .unwrap();
    spawn_preset(
        &preset,
        &mut app.world_mut().commands(),
        &mut meshes,
        &mut materials,
        &datasets,
    );
    app.world_mut().insert_resource(meshes);
    app.world_mut().insert_resource(materials);
    app.world_mut().flush();
    app.world_mut().trigger(TriggerCompilation);
    app.world_mut().flush();
    let compiled = &app.world().resource::<GraphIRResource>().0;
    assert!(
        matches!(&compiled.graph().nodes[&3], crate::bayesian_core::NodeIR::Random { dist_type, .. } if dist_type == "Gamma")
    );
    let plate = &compiled.graph().plates[&6];
    assert_eq!(plate.n, 200);
    assert_eq!(plate.mapping.len(), 1);
    assert_eq!(plate.mapping[&7], "x");
    assert!(!plate.mapping.contains_key(&17));
    assert_eq!(compiled.node_plate_path(17), Some(&[6][..]));
    let result = compiled.run_inference(42, 8, 20).unwrap();
    assert_eq!(result.n_samples, 8);
    assert_eq!(result.samples_by_node[&17][0].len(), 200);
    assert!(!result.samples_by_node.contains_key(&7));
    assert!(
        result
            .traces
            .iter()
            .all(|trace| trace.total_log_weight().is_finite())
    );
}

#[test]
fn logistic_construction_reference_model_fits_the_task_data() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<ColorMaterial>>()
        .add_observer(crate::bevy_to_fugue::compilation::compile);
    let scalar = |id, position, value| PresetNode::Scalar {
        id,
        position,
        value,
        name: None,
    };
    let random =
        |id, position, name, distribution: &'static str, sources: Vec<u32>| PresetNode::Random {
            id,
            position,
            name: Some(name),
            distribution,
            parameters: sources
                .iter()
                .enumerate()
                .map(|(i, &source)| PresetParameter {
                    name: crate::nodes::distribution_params()[distribution][i].0,
                    source: Some(source),
                })
                .collect(),
        };
    let compute = |id, position, operation, sources: Vec<u32>| PresetNode::Compute {
        id,
        position,
        operation,
        parameters: sources
            .iter()
            .enumerate()
            .map(|(i, &source)| PresetParameter {
                name: crate::nodes::compute_params(&operation)[i].0,
                source: Some(source),
            })
            .collect(),
    };
    let mut preset = logistic_construction_preset();
    preset.nodes.extend([
        scalar(2, [-400., 350.], 0.),
        scalar(3, [-200., 350.], 1.5),
        random(4, [-350., 220.], "intercept", "Normal", vec![2, 3]),
        random(5, [-100., 220.], "slope", "Normal", vec![2, 3]),
        PresetNode::Integer {
            id: 6,
            position: [500., 300.],
            value: 1,
            name: None,
        },
        compute(7, [60., -60.], Operation::Multiply, vec![5, 1]),
        compute(8, [200., -60.], Operation::Add, vec![4, 7]),
        compute(9, [320., -60.], Operation::InverseLogit, vec![8]),
        random(10, [400., 40.], "failed", "Binomial", vec![6, 9]),
        compute(11, [650., 120.], Operation::Multiply, vec![5, 6]),
        compute(12, [650., 0.], Operation::Add, vec![4, 11]),
        compute(13, [650., -120.], Operation::InverseLogit, vec![12]),
        random(14, [650., -240.], "prediction", "Binomial", vec![6, 13]),
    ]);
    preset.plates[0].mapping.push(PresetMapping {
        node: 10,
        column: "failed",
    });
    let datasets = Datasets {
        datasets: crate::graph::discrete_datasets(),
    };
    validate_preset(&preset, &datasets).unwrap();
    let mut meshes = app.world_mut().remove_resource::<Assets<Mesh>>().unwrap();
    let mut materials = app
        .world_mut()
        .remove_resource::<Assets<ColorMaterial>>()
        .unwrap();
    spawn_preset(
        &preset,
        &mut app.world_mut().commands(),
        &mut meshes,
        &mut materials,
        &datasets,
    );
    app.world_mut().insert_resource(meshes);
    app.world_mut().insert_resource(materials);
    app.world_mut().flush();
    app.world_mut().trigger(TriggerCompilation);
    app.world_mut().flush();
    let compiled = &app.world().resource::<GraphIRResource>().0;
    let result = compiled.run_inference(42, 5000, 1000).unwrap();
    assert_eq!(result.n_samples, 5000);
    let slope = result.samples_for_node(5).unwrap();
    let slope_mean = slope[0].samples.iter().map(|s| s.value).sum::<f64>() / 5000.;
    assert!(
        slope_mean > 0.,
        "expected the task's increasing failure trend"
    );
    let predicted = result.samples_for_node(14).unwrap();
    assert!(
        predicted[0]
            .samples
            .iter()
            .all(|s| s.value == 0. || s.value == 1.)
    );
    assert_eq!(Operation::InverseLogit.name(), "Sigmoid");
}

#[test]
fn debugging_mixtures_compile_and_run_with_three_or_four_components() {
    for components in [3, 4] {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<ColorMaterial>>()
            .add_observer(crate::bevy_to_fugue::compilation::compile);
        let preset = crate::graph::study_mixtures::mixture_debugging_model(components);
        let datasets = Datasets {
            datasets: crate::graph::discrete_datasets(),
        };
        validate_preset(&preset, &datasets).unwrap();
        let mut meshes = app.world_mut().remove_resource::<Assets<Mesh>>().unwrap();
        let mut materials = app
            .world_mut()
            .remove_resource::<Assets<ColorMaterial>>()
            .unwrap();
        spawn_preset(
            &preset,
            &mut app.world_mut().commands(),
            &mut meshes,
            &mut materials,
            &datasets,
        );
        app.world_mut().insert_resource(meshes);
        app.world_mut().insert_resource(materials);
        app.world_mut().flush();
        app.world_mut().trigger(TriggerCompilation);
        app.world_mut().flush();
        let compiled = &app.world().resource::<GraphIRResource>().0;
        assert_eq!(compiled.graph().plates[&100].n, 320);
        assert_eq!(compiled.node_plate_path(50), Some(&[100][..]));
        assert_eq!(compiled.node_plate_path(60), Some(&[][..]));
        let result = compiled.run_inference(42, 3000, 1000).unwrap();
        assert_eq!(result.n_samples, 3000);
        let future = result.samples_for_node(62).unwrap();
        assert_eq!(future.len(), 1);
        assert!(
            future[0]
                .samples
                .iter()
                .all(|sample| sample.value.is_finite())
        );
        for id in [50, 60] {
            for instance in result.samples_for_node(id).unwrap() {
                assert!(
                    instance
                        .samples
                        .iter()
                        .all(|sample| sample.value >= 0. && sample.value < components as f64)
                );
            }
        }
    }
}
