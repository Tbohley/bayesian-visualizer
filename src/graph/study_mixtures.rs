//! Complete starting model for the mixture debugging task.
use super::discrete_presets::{compute, random, scalar};
use super::*;
use crate::nodes::Operation;

pub(crate) fn mixture_debugging_preset() -> GraphPreset {
    mixture_debugging_model(3)
}

// Also used to verify a participant's possible four-component revision.
pub(super) fn mixture_debugging_model(components: usize) -> GraphPreset {
    assert!(matches!(components, 3 | 4));
    let centers: &[f64] = if components == 3 {
        &[2., 4.5, 7.9]
    } else {
        &[2., 4.5, 7., 8.8]
    };
    let mut nodes = vec![
        scalar(1, -230., 310., 1.),
        scalar(2, -230., 150., 2.5),
        scalar(3, 220., -210., 0.6),
    ];
    let mut weights = Vec::new();
    let mut means = Vec::new();
    for (j, &center) in centers.iter().enumerate() {
        let id = j as u32;
        // Match the compact rows and short links of the hand-arranged mixture.
        let x = 30. + (j as f32 - (components - 1) as f32 / 2.) * 120.;
        nodes.push(random(
            10 + id,
            x,
            230.,
            ["mix1", "mix2", "mix3", "mix4"][j],
            "Gamma",
            &[1, 1],
        ));
        nodes.push(scalar(20 + id, x, 150., center));
        nodes.push(random(
            30 + id,
            x,
            70.,
            ["mu1", "mu2", "mu3", "mu4"][j],
            "Normal",
            &[20 + id, 2],
        ));
        weights.push(10 + id);
        means.push(30 + id);
    }
    nodes.push(compute(40, 340., 130., Operation::Collect, &weights));
    nodes.push(compute(41, 340., 40., Operation::Normalize, &[40]));
    for (class_id, mux_id, reading_id, x, y, class_name, reading_name) in [
        (50, 51, 52, -80., -75., "bundle", "weight_kg"),
        (60, 61, 62, 270., -75., "new_type", "new_weight"),
    ] {
        nodes.push(random(class_id, x, y, class_name, "Categorical", &[41]));
        let mut sources = vec![class_id];
        sources.extend(&means);
        nodes.push(compute(
            mux_id,
            x + 130.,
            y - 15.,
            Operation::Multiplex,
            &sources,
        ));
        nodes.push(random(
            reading_id,
            x + 130.,
            y - 135.,
            reading_name,
            "Normal",
            &[mux_id, 3],
        ));
    }
    GraphPreset {
        id: "mixture_debugging",
        title: "Mixture debugging",
        description: "Investigate the supplied model and parcel weights.",
        study_condition: Some("debugging"),
        nodes,
        plates: vec![PresetPlate {
            id: 100,
            bounds: PresetBounds {
                min: [-150., -260.],
                max: [150., 15.],
            },
            dataset_id: "parcel_weights.csv",
            mapping: vec![PresetMapping {
                node: 52,
                column: "weight_kg",
            }],
        }],
    }
}
