use bevy::prelude::*;

use crate::{
    graph::{GraphPreset, PresetBounds, PresetMapping, PresetNode, PresetParameter, PresetPlate},
    nodes::Operation,
};

pub const SIDEBAR_WIDTH: f32 = 300.0;

pub const RANDOM_NODE_RAD: f32 = 20.0;
pub const COMPUTE_NODE_RAD: f32 = 18.0;
pub const SCALAR_NODE_RAD: f32 = 7.0;
pub const NODE_BORDER_WEIGHT: f32 = 4.0;
pub const MAX_NODE_NAME_CHARS: usize = 10;
pub const RANDOM_NODE_NAME_ADVANCE: f32 = 9.0;

pub const ARROW_THICKNESS: f32 = 2.0;
pub const ARROW_TIP_WIDTH_RATIO: f32 = 10.0;
pub const ARROW_TIP_LENGTH: f32 = 10.0;

pub const NODE_LABEL_FONT_SIZE_SMALL: i32 = 12;
pub const NODE_LABEL_FONT_SIZE: i32 = 20;

/// The shared font style for every text entity in the application.
///
/// Keep font sizes at each call site; this only centralizes the font face and
/// other style defaults so they can be changed application-wide later.
pub fn text_font() -> TextFont {
    TextFont::default()
}

pub const CURSOR_LINK_START: &str = "cursors/shift_held.png";
pub const CURSOR_FINISH_LINK: &str = "cursors/finish_link.png";

pub const PLATE_Z: f32 = 0.5;
pub const MIN_PLATE_EXTENT: f32 = 8.0;
pub const PLATE_BORDER_THICKNESS: f32 = 7.0;

//colors
pub const CANVAS_COLOR: Color = Color::WHITE; // white
pub const NODE_NAME_COLOR: Color = Color::BLACK;
pub const BUTTON_COLOR: Color = Color::BLACK;
pub const RANDOM_NODE_COLOR: Color = Color::srgb(1.0, 0., 0.); //red
pub const COMPUTE_NODE_COLOR: Color = Color::srgb(0.77, 0.89, 0.86); //dull teal
pub const SCALAR_NODE_COLOR: Color = Color::srgb(0.65, 0.51, 0.57); //lavendar
pub const ARROW_COLOR: Color = Color::BLACK; //light yellow-ish
pub const ERR_COLOR: Color = Color::srgb(0.45, 0.05, 0.05); //red
pub const SAMPLE_COLOR: Color = Color::srgb(0.05, 0.05, 0.45); //blue
pub const ERR_BORDER_COLOR: Color = Color::srgb(0.9, 0.15, 0.15); //bright red
pub const SELECTION_INDICATOR_COLOR: Color = Color::srgb(123. / 255., 130. / 255., 76. / 255.); //army green
pub const PLATE_COLOR: Color = Color::srgb(0.04, 0.20, 0.48);

#[derive(Component)]
pub struct Canvas;

pub fn bundled_presets() -> Vec<GraphPreset> {
    let mut presets = vec![
        GraphPreset {
            id: "lin_reg",
            title: "Linear Regression",
            description: "Simple linear regression between SAT scores and GPA",
            study_condition: None,
            nodes: vec![
                PresetNode::Random {
                    id: 2,
                    position: [-75.14453, 49.648426],
                    name: Some("x"),
                    distribution: "Normal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(10),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(11),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 3,
                    position: [244.4922, 50.23828],
                    name: Some("y"),
                    distribution: "Normal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(8),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(4),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 4,
                    position: [252.98438, 173.88278],
                    name: Some("s"),
                    distribution: "LogNormal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(9),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(17),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 5,
                    position: [-106.093765, 187.28903],
                    name: Some("a"),
                    distribution: "Normal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(12),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(13),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 6,
                    position: [99.6016, 204.73828],
                    name: Some("b"),
                    distribution: "Normal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(14),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(15),
                        },
                    ],
                },
                PresetNode::Compute {
                    id: 7,
                    position: [1.957016, 48.085926],
                    operation: Operation::Multiply,
                    parameters: vec![
                        PresetParameter {
                            name: "first",
                            source: Some(5),
                        },
                        PresetParameter {
                            name: "second",
                            source: Some(2),
                        },
                    ],
                },
                PresetNode::Compute {
                    id: 8,
                    position: [109.83594, 43.75391],
                    operation: Operation::Add,
                    parameters: vec![
                        PresetParameter {
                            name: "first",
                            source: Some(6),
                        },
                        PresetParameter {
                            name: "second",
                            source: Some(7),
                        },
                    ],
                },
                PresetNode::Compute {
                    id: 9,
                    position: [241.4375, 251.81248],
                    operation: Operation::Logarithm,
                    parameters: vec![PresetParameter {
                        name: "input",
                        source: Some(16),
                    }],
                },
                PresetNode::Scalar {
                    id: 10,
                    position: [-186.27344, 81.90624],
                    value: 2.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 11,
                    position: [-181.6836, 9.242197],
                    value: 1.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 12,
                    position: [-182.0586, 277.2695],
                    value: 500.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 13,
                    position: [-54.433563, 279.99606],
                    value: 200.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 14,
                    position: [56.71095, 256.05075],
                    value: 800.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 15,
                    position: [155.64842, 252.37497],
                    value: 300.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 16,
                    position: [226.14844, 315.80856],
                    value: 80.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 17,
                    position: [315.4297, 192.332],
                    value: 1.0,
                    name: None,
                },
            ],
            plates: vec![PresetPlate {
                id: 1,
                bounds: PresetBounds {
                    min: [-125.51563, -2.8125076],
                    max: [323.51953, 107.65624],
                },
                dataset_id: "SATandGPA.csv",
                mapping: vec![
                    PresetMapping {
                        node: 2,
                        column: "GPA",
                    },
                    PresetMapping {
                        node: 3,
                        column: "SAT",
                    },
                ],
            }],
        },
        GraphPreset {
            id: "Fugue Gaussian Mixture",
            title: "Fugue Gaussian Mixture",
            description: "Learn two Gaussian components and latent class assignments from 200 synthetic scalar observations generated with seed 42: weights 0.4/0.6, means -1/+1, and standard deviations 0.35/0.5. The CSV includes true labels for reference; only x is observed.",
            study_condition: None,
            nodes: vec![
                PresetNode::Random {
                    id: 1,
                    position: [164.91014, 32.273453],
                    name: Some("pi1"),
                    distribution: "Beta",
                    parameters: vec![
                        PresetParameter {
                            name: "alpha",
                            source: Some(10),
                        },
                        PresetParameter {
                            name: "beta",
                            source: Some(11),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 2,
                    position: [10.796875, 84.83595],
                    name: Some("mu1"),
                    distribution: "Normal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(13),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(12),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 3,
                    position: [97.20312, 79.10547],
                    name: Some("sig1"),
                    distribution: "Gamma",
                    parameters: vec![
                        PresetParameter {
                            name: "shape",
                            source: Some(10),
                        },
                        PresetParameter {
                            name: "rate",
                            source: Some(11),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 4,
                    position: [199.01953, 87.761734],
                    name: Some("mu2"),
                    distribution: "Normal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(13),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(12),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 5,
                    position: [277.16016, 86.796875],
                    name: Some("sig2"),
                    distribution: "Gamma",
                    parameters: vec![
                        PresetParameter {
                            name: "shape",
                            source: Some(11),
                        },
                        PresetParameter {
                            name: "rate",
                            source: Some(10),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 7,
                    position: [147.66797, -202.97653],
                    name: None,
                    distribution: "Normal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(8),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(9),
                        },
                    ],
                },
                PresetNode::Compute {
                    id: 8,
                    position: [70.65236, -106.39455],
                    operation: Operation::Multiplex,
                    parameters: vec![
                        PresetParameter {
                            name: "selector",
                            source: Some(17),
                        },
                        PresetParameter {
                            name: "class",
                            source: Some(2),
                        },
                        PresetParameter {
                            name: "class",
                            source: Some(4),
                        },
                    ],
                },
                PresetNode::Compute {
                    id: 9,
                    position: [221.5547, -135.2344],
                    operation: Operation::Multiplex,
                    parameters: vec![
                        PresetParameter {
                            name: "selector",
                            source: Some(17),
                        },
                        PresetParameter {
                            name: "class",
                            source: Some(3),
                        },
                        PresetParameter {
                            name: "class",
                            source: Some(5),
                        },
                    ],
                },
                PresetNode::Scalar {
                    id: 10,
                    position: [20.480473, 309.71878],
                    value: 1.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 11,
                    position: [60.515625, 307.95706],
                    value: 1.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 12,
                    position: [-71.210945, 197.76173],
                    value: 0.5,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 13,
                    position: [-63.121094, 236.70705],
                    value: 0.0,
                    name: None,
                },
                PresetNode::Compute {
                    id: 14,
                    position: [142.95313, -48.648453],
                    operation: Operation::Collect,
                    parameters: vec![
                        PresetParameter {
                            name: "element",
                            source: Some(1),
                        },
                        PresetParameter {
                            name: "element",
                            source: Some(15),
                        },
                    ],
                },
                PresetNode::Compute {
                    id: 15,
                    position: [207.0039, -62.050766],
                    operation: Operation::Subtract,
                    parameters: vec![
                        PresetParameter {
                            name: "first",
                            source: Some(16),
                        },
                        PresetParameter {
                            name: "second",
                            source: Some(1),
                        },
                    ],
                },
                PresetNode::Scalar {
                    id: 16,
                    position: [269.46875, -62.7422],
                    value: 1.0,
                    name: None,
                },
                PresetNode::Random {
                    id: 17,
                    position: [145.74217, -106.88279],
                    name: Some("z"),
                    distribution: "Categorical",
                    parameters: vec![PresetParameter {
                        name: "probabilities",
                        source: Some(14),
                    }],
                },
            ],
            plates: vec![PresetPlate {
                id: 6,
                bounds: PresetBounds {
                    min: [11.804697, -244.66797],
                    max: [332.60156, -20.00782],
                },
                dataset_id: "fugue_gaussian_mixture.csv",
                mapping: vec![PresetMapping {
                    node: 7,
                    column: "x",
                }],
            }],
        },
        GraphPreset {
            id: "poly_reg",
            title: "Quadratic Regression",
            description: "Replace me",
            study_condition: None,
            nodes: vec![
                PresetNode::Random {
                    id: 2,
                    position: [-87.89453, 265.24216],
                    name: Some("a"),
                    distribution: "Normal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(14),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(15),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 3,
                    position: [-12.3828125, 269.91794],
                    name: Some("b"),
                    distribution: "Normal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(14),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(15),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 4,
                    position: [118.75778, 273.32813],
                    name: Some("c"),
                    distribution: "Normal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(14),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(15),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 5,
                    position: [199.23828, 257.17575],
                    name: Some("s"),
                    distribution: "LogNormal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(17),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(16),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 6,
                    position: [-131.46484, -0.30860138],
                    name: Some("x"),
                    distribution: "Normal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(12),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(13),
                        },
                    ],
                },
                PresetNode::Random {
                    id: 7,
                    position: [212.51172, 87.63281],
                    name: Some("y"),
                    distribution: "Normal",
                    parameters: vec![
                        PresetParameter {
                            name: "mean",
                            source: Some(11),
                        },
                        PresetParameter {
                            name: "std_dev",
                            source: Some(5),
                        },
                    ],
                },
                PresetNode::Compute {
                    id: 8,
                    position: [-138.64063, 129.58594],
                    operation: Operation::Power,
                    parameters: vec![
                        PresetParameter {
                            name: "base",
                            source: Some(6),
                        },
                        PresetParameter {
                            name: "exponent",
                            source: Some(18),
                        },
                    ],
                },
                PresetNode::Compute {
                    id: 9,
                    position: [-78.57812, 133.83202],
                    operation: Operation::Multiply,
                    parameters: vec![
                        PresetParameter {
                            name: "first",
                            source: Some(8),
                        },
                        PresetParameter {
                            name: "second",
                            source: Some(2),
                        },
                    ],
                },
                PresetNode::Compute {
                    id: 10,
                    position: [-0.417984, -1.2109375],
                    operation: Operation::Multiply,
                    parameters: vec![
                        PresetParameter {
                            name: "first",
                            source: Some(6),
                        },
                        PresetParameter {
                            name: "second",
                            source: Some(3),
                        },
                    ],
                },
                PresetNode::Compute {
                    id: 11,
                    position: [126.77736, 87.031235],
                    operation: Operation::Add,
                    parameters: vec![
                        PresetParameter {
                            name: "first",
                            source: Some(19),
                        },
                        PresetParameter {
                            name: "second",
                            source: Some(4),
                        },
                    ],
                },
                PresetNode::Scalar {
                    id: 12,
                    position: [-238.10156, 19.761707],
                    value: 0.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 13,
                    position: [-237.98047, -39.82811],
                    value: 1.5,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 14,
                    position: [-65.402336, 338.67575],
                    value: 0.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 15,
                    position: [-9.644539, 334.3984],
                    value: 5.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 16,
                    position: [190.13672, 321.22653],
                    value: 5.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 17,
                    position: [145.04297, 312.98434],
                    value: 0.0,
                    name: None,
                },
                PresetNode::Scalar {
                    id: 18,
                    position: [-236.3086, 127.69531],
                    value: 2.0,
                    name: None,
                },
                PresetNode::Compute {
                    id: 19,
                    position: [58.835907, 86.98436],
                    operation: Operation::Add,
                    parameters: vec![
                        PresetParameter {
                            name: "first",
                            source: Some(10),
                        },
                        PresetParameter {
                            name: "second",
                            source: Some(9),
                        },
                    ],
                },
            ],
            plates: vec![PresetPlate {
                id: 1,
                bounds: PresetBounds {
                    min: [-182.67578, -38.87111],
                    max: [271.9453, 191.82811],
                },
                dataset_id: "poly_reg.csv",
                mapping: vec![
                    PresetMapping {
                        node: 6,
                        column: "sample_x",
                    },
                    PresetMapping {
                        node: 7,
                        column: "sample_y",
                    },
                ],
            }],
        },
    ];
    presets.extend(crate::graph::discrete_presets());
    presets
}
