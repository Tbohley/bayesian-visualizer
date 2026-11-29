pub mod compilation;
pub mod inference;
mod ir;
#[cfg(not(target_arch = "wasm32"))]
use crate::bayesian_core::ControlledInferenceResult;
#[cfg(target_arch = "wasm32")]
use crate::bayesian_core::InferenceRunner;
use crate::bayesian_core::{CompiledGraph, InferenceResult, graph_checks::PosteriorValues};
use bevy::prelude::*;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicUsize},
};

#[derive(Resource)]
pub struct GraphIRResource(pub CompiledGraph);

#[derive(Resource)]
pub struct InferenceResultResource(pub InferenceResult);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InferenceResultState {
    Running,
    Paused,
    Complete,
    Cancelled,
    Failed,
}

/// Presentation metadata that remains available after a partial run is kept.
#[derive(Resource)]
pub struct InferenceStatusResource {
    pub state: InferenceResultState,
    pub requested_samples: usize,
}

pub struct InferenceControl {
    pub cancel_requested: AtomicBool,
    pub discard_result: AtomicBool,
    pub pause_requested: AtomicBool,
    pub paused: AtomicBool,
    pub target_samples: AtomicUsize,
    pub accepted: AtomicUsize,
    pub proposed: AtomicUsize,
    pub warmup_completed: AtomicUsize,
    pub samples_completed: AtomicUsize,
    pub pending_draws: Mutex<Vec<PosteriorValues>>,
}

impl InferenceControl {
    pub fn new() -> Self {
        Self {
            cancel_requested: AtomicBool::new(false),
            discard_result: AtomicBool::new(false),
            pause_requested: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            target_samples: AtomicUsize::new(0),
            accepted: AtomicUsize::new(0),
            proposed: AtomicUsize::new(0),
            warmup_completed: AtomicUsize::new(0),
            samples_completed: AtomicUsize::new(0),
            pending_draws: Mutex::new(Vec::new()),
        }
    }
}

#[derive(Resource)]
pub struct InferenceJob {
    #[cfg(not(target_arch = "wasm32"))]
    pub task: Mutex<std::sync::mpsc::Receiver<Result<ControlledInferenceResult, String>>>,
    #[cfg(target_arch = "wasm32")]
    pub runner: InferenceRunner,
    pub control: Arc<InferenceControl>,
    pub seed: u64,
    pub requested_samples: usize,
    pub auto_histogram_opened: bool,
    pub requested_warmup: usize,
    /// Lowest-ID unobserved random node at launch, used for the automatic
    /// live histogram when the user has not opened a result view themselves.
    pub auto_histogram_node: Option<u32>,
    pub node_extents: std::collections::HashMap<u32, Vec<usize>>,
    pub node_shapes: std::collections::HashMap<u32, crate::bayesian_core::NodeShape>,
    pub plot_refresh_elapsed: f32,
}

#[derive(Event)]
pub struct TriggerCompilation;

#[derive(Event)]
pub struct DeleteInferenceResults;

#[derive(Event)]
pub struct RestartInference;

impl Drop for InferenceJob {
    fn drop(&mut self) {
        self.control
            .cancel_requested
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}
