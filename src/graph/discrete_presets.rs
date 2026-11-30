//! Reproducible examples of coin-bias inference and sensor fault classification.
use super::*;
use crate::nodes::Operation;
pub(super) fn scalar(id: u32, x: f32, y: f32, value: f64) -> PresetNode {
    PresetNode::Scalar {
        id,
        position: [x, y],
        value,
        name: None,
    }
}
fn integer(id: u32, x: f32, y: f32, value: i64) -> PresetNode {
    PresetNode::Integer {
        id,
        position: [x, y],
        value,
        name: None,
    }
}
pub(super) fn compute(
    id: u32,
    x: f32,
    y: f32,
    operation: Operation,
    sources: &[u32],
) -> PresetNode {
    PresetNode::Compute {
        id,
        position: [x, y],
        operation,
        parameters: sources
            .iter()
            .enumerate()
            .map(|(index, &id)| PresetParameter {
                name: crate::nodes::compute_params(&operation).get(index).map_or(
                    if operation == Operation::Multiplex {
                        "class"
                    } else {
                        "element"
                    },
                    |p| p.0,
                ),
                source: Some(id),
            })
            .collect(),
    }
}
pub(super) fn random(
    id: u32,
    x: f32,
    y: f32,
    name: &'static str,
    distribution: &'static str,
    sources: &[u32],
) -> PresetNode {
    PresetNode::Random {
        id,
        position: [x, y],
        name: Some(name),
        distribution,
        parameters: sources
            .iter()
            .enumerate()
            .map(|(index, &id)| PresetParameter {
                name: crate::nodes::distribution_params()[distribution][index].0,
                source: Some(id),
            })
            .collect(),
    }
}
pub(crate) fn discrete_presets() -> Vec<GraphPreset> {
    vec![
        GraphPreset {
            id: "coin_binomial",
            title: "Bayesian coin flip",
            study_condition: None,
            description: "Fugue Bayesian Coin Flip tutorial: Beta(2,2) prior and H,T,H,H,T,H,H,T,H,H observations (7 heads, 3 tails). The exact posterior is Beta(9,5), with mean 9/14. Bernoulli flips are Binomial(1,p). Click future for heads in the next 20 flips.",
            nodes: vec![
                // https://fugue.run/tutorials/foundation/bayesian-coin-flip.html
                scalar(1, -230., 160., 2.),
                integer(2, 20., 160., 1),
                random(3, -130., 40., "coin_bias", "Beta", &[1, 1]),
                integer(4, 290., 160., 20),
                random(5, 60., -130., "flip", "Binomial", &[2, 3]),
                random(6, 290., -20., "future", "Binomial", &[4, 3]),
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
        },
        GraphPreset {
            id: "sensor_mixture",
            title: "Sensor faults: a Gaussian mixture",
            study_condition: None,
            description: "Classify 12 synthetic equipment-temperature readings as healthy (category 0, baseline 20 C) or faulty (category 1). Learn the fault fraction and positive excess temperature. Known calibration SDs are 1 C and 2 C. Click state and select a plate row to inspect an individual reading; category labels are identified by the positive shift.",
            nodes: vec![
                scalar(1, -470., 300., 2.),
                scalar(2, -320., 300., 1.),
                random(3, -470., 180., "fault_p", "Beta", &[1, 1]),
                compute(4, -290., 120., Operation::Subtract, &[2, 3]),
                compute(5, -220., 10., Operation::Collect, &[4, 3]),
                scalar(6, -30., 300., 20.),
                scalar(7, 120., 300., 4.),
                scalar(8, 270., 300., 0.5),
                random(9, 170., 180., "shift", "Gamma", &[7, 8]),
                compute(10, 40., 110., Operation::Add, &[6, 9]),
                scalar(11, 380., 100., 1.),
                scalar(12, 530., 100., 2.),
                random(13, 200., -120., "state", "Categorical", &[5]),
                compute(14, 350., -160., Operation::Multiplex, &[13, 6, 10]),
                compute(15, 520., -160., Operation::Multiplex, &[13, 11, 12]),
                random(16, 430., -270., "temp", "Normal", &[14, 15]),
            ],
            plates: vec![PresetPlate {
                id: 100,
                bounds: PresetBounds {
                    min: [100., -340.],
                    max: [630., -60.],
                },
                dataset_id: "sensor_faults.csv",
                mapping: vec![PresetMapping {
                    node: 16,
                    column: "temperature",
                }],
            }],
        },
    ]
}
pub(crate) fn discrete_datasets() -> Vec<Dataset> {
    vec![
        Dataset::from_csv(
            "parcel_weights.csv",
            include_bytes!("../../assets/data/parcel_weights.csv"),
        )
        .expect("mixture debugging parcel weights should be valid"),
        Dataset::from_csv(
            "component_failures.csv",
            include_bytes!("../../assets/data/component_failures.csv"),
        )
        .expect("component inspection data should be valid"),
        Dataset::from_csv(
            "coin_flips.csv",
            include_bytes!("../../assets/data/coin_flips.csv"),
        )
        .expect("coin flip data should be valid"),
        Dataset::from_csv(
            "sensor_faults.csv",
            include_bytes!("../../assets/data/sensor_faults.csv"),
        )
        .expect("sensor fault data should be valid"),
    ]
}
