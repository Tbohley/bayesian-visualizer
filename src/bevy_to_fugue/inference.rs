//! Inference launch, live draw streaming, cancellation, and progress.
use super::*;
use crate::bayesian_core::InferenceStep;
use crate::bayesian_core::*;
use crate::constants::*;
use crate::data_vis::{
    CloseHistogramPanel, HistogramView, JointDistributionView, OpenHistogramPanel,
    OpenJointDistributionView, PlateIndexSelections, SampleSelections,
};
use crate::graph::*;
use crate::nodes::*;
use crate::sidebar::{NumberOfSamplesTextbox, NumberOfWarmupTextbox, RandomSeedTextbox};
use crate::ui::ErrorToast;
#[cfg(target_arch = "wasm32")]
use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::text::EditableText;
use std::collections::HashMap;
use std::sync::{Arc, atomic::Ordering};
#[cfg(target_arch = "wasm32")]
use std::time::Duration;

#[derive(Event)]
pub(crate) struct InferenceRequest;

pub fn run_inference(_: On<Pointer<Click>>, mut commands: Commands) {
    commands.trigger(InferenceRequest);
}

pub fn restart_inference(_: On<RestartInference>, mut commands: Commands) {
    commands.trigger(DeleteInferenceResults);
}

pub(crate) fn process_inference_request(
    _: On<InferenceRequest>,
    mut commands: Commands,
    inference_job: Option<ResMut<InferenceJob>>,
    graph_resource: Option<Res<GraphIRResource>>,
    seed_text: Single<&EditableText, With<RandomSeedTextbox>>,
    sample_text: Single<&EditableText, With<NumberOfSamplesTextbox>>,
    warmup_text: Single<&EditableText, With<NumberOfWarmupTextbox>>,
    random_nodes: Query<(&GraphNode, Has<ObservedNode>), With<RandomNode>>,
) {
    if let Some(mut job) =
        inference_job.filter(|j| !j.control.discard_result.load(Ordering::Relaxed))
    {
        let completed = job.control.samples_completed.load(Ordering::Relaxed);
        if job.control.pause_requested.load(Ordering::Relaxed)
            || job.control.paused.load(Ordering::Relaxed)
            || completed >= job.requested_samples
        {
            // A continuation is open-ended; only Pause or deletion stops it.
            job.requested_samples = usize::MAX;
            job.control
                .target_samples
                .store(usize::MAX, Ordering::Relaxed);
            job.control.pause_requested.store(false, Ordering::Relaxed);
            job.control.paused.store(false, Ordering::Relaxed);
            commands.insert_resource(InferenceStatusResource {
                state: InferenceResultState::Running,
                requested_samples: job.requested_samples,
            });
        } else {
            job.control.pause_requested.store(true, Ordering::Relaxed);
        }
        return;
    }

    // Never leave a visualization of superseded posterior draws on screen.
    commands.trigger(CloseHistogramPanel);
    let Some(compiled) = graph_resource else {
        commands.trigger(ErrorToast {
            text: "Graph not compiled.".to_string(),
            color: ERR_COLOR,
        });
        return;
    };

    let seed_string = seed_text.value().to_string();
    let seed = if seed_string.trim().is_empty() {
        rand::random::<u64>()
    } else {
        match seed_string.trim().parse::<u64>() {
            Ok(seed) => seed,
            Err(_) => {
                commands.trigger(ErrorToast {
                    text: "Random seed must be a non-negative whole number or blank.".to_string(),
                    color: ERR_COLOR,
                });
                return;
            }
        }
    };

    let n_samples = match parse_positive_count(&sample_text, "number of samples") {
        Ok(value) => value,
        Err(error) => {
            commands.trigger(ErrorToast {
                text: error,
                color: ERR_COLOR,
            });
            return;
        }
    };
    let n_warmup = match parse_count(&warmup_text, "number of rounds") {
        Ok(value) => value,
        Err(error) => {
            commands.trigger(ErrorToast {
                text: error,
                color: ERR_COLOR,
            });
            return;
        }
    };

    println!("Running inference: seed={seed}, samples={n_samples}, warmup={n_warmup}");
    let auto_histogram_node = random_nodes
        .iter()
        .filter_map(|(node, observed)| (!observed).then_some(node.0))
        .min();
    commands.remove_resource::<InferenceResultResource>();
    commands.remove_resource::<SampleSelections>();
    commands.remove_resource::<PlateIndexSelections>();
    commands.remove_resource::<crate::data_vis::categorical::CategorySelectionJobs>();
    commands.remove_resource::<crate::data_vis::joint_data::JointSelectionJobs>();
    commands.remove_resource::<crate::data_vis::InferredClassPage>();
    commands.insert_resource(InferenceStatusResource {
        state: InferenceResultState::Running,
        requested_samples: n_samples,
    });

    let compiled_graph = compiled.0.clone();
    let node_extents = compiled_graph.posterior_node_extents();
    let node_shapes = compiled_graph.node_shapes().clone();
    let control = Arc::new(InferenceControl::new());
    control.target_samples.store(n_samples, Ordering::Relaxed);

    #[cfg(not(target_arch = "wasm32"))]
    {
        let worker_control = Arc::clone(&control);
        let (sender, receiver) = std::sync::mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("bayesian-inference".into())
            .spawn(move || {
                let result = (|| {
                    let mut runner = compiled_graph.inference_runner(seed, n_samples, n_warmup)?;
                    loop {
                        if worker_control.cancel_requested.load(Ordering::Relaxed) {
                            if let InferenceStep::Complete(outcome) = runner.step(true)? {
                                return Ok(outcome);
                            }
                        }
                        let target = worker_control.target_samples.load(Ordering::Relaxed);
                        let completed = worker_control.samples_completed.load(Ordering::Relaxed);
                        if worker_control.pause_requested.load(Ordering::Relaxed)
                            || completed >= target
                        {
                            let (accepted, proposed) = runner.acceptance_counts();
                            worker_control.accepted.store(accepted, Ordering::Relaxed);
                            worker_control.proposed.store(proposed, Ordering::Relaxed);
                            worker_control.paused.store(true, Ordering::Relaxed);
                            // This dedicated worker sleeps while paused; Bevy's UI thread never waits.
                            std::thread::sleep(std::time::Duration::from_millis(10));
                            continue;
                        }
                        worker_control.paused.store(false, Ordering::Relaxed);
                        runner.extend_to(target);
                        match runner.step(false)? {
                            InferenceStep::Warmup { completed } => worker_control
                                .warmup_completed
                                .store(completed, Ordering::Relaxed),
                            InferenceStep::WarmupComplete => {}
                            InferenceStep::Sample { draw_index, values } => {
                                worker_control
                                    .samples_completed
                                    .store(draw_index + 1, Ordering::Relaxed);
                                worker_control
                                    .pending_draws
                                    .lock()
                                    .expect("inference draw queue should not be poisoned")
                                    .push(values);
                                if draw_index % 32 == 0 {
                                    let (accepted, proposed) = runner.acceptance_counts();
                                    worker_control.accepted.store(accepted, Ordering::Relaxed);
                                    worker_control.proposed.store(proposed, Ordering::Relaxed);
                                }
                            }
                            InferenceStep::Complete(outcome) => return Ok(outcome),
                        }
                    }
                })();
                let _ = sender.send(result);
            });
        if let Err(error) = worker {
            commands.remove_resource::<InferenceStatusResource>();
            commands.trigger(ErrorToast {
                text: format!("Could not start inference: {error}"),
                color: ERR_COLOR,
            });
            return;
        }

        commands.insert_resource(InferenceJob {
            task: std::sync::Mutex::new(receiver),
            control,
            seed,
            requested_samples: n_samples,
            auto_histogram_opened: false,
            requested_warmup: n_warmup,
            auto_histogram_node,
            node_extents,
            node_shapes,
            plot_refresh_elapsed: 0.1,
        });
        commands.trigger(crate::ui::editor::InspectModel);
    }

    #[cfg(target_arch = "wasm32")]
    {
        let runner = match compiled_graph.inference_runner(seed, n_samples, n_warmup) {
            Ok(runner) => runner,
            Err(error) => {
                commands.insert_resource(InferenceStatusResource {
                    state: InferenceResultState::Failed,
                    requested_samples: n_samples,
                });
                commands.trigger(ErrorToast {
                    text: format!("Could not start inference: {error}"),
                    color: ERR_COLOR,
                });
                return;
            }
        };
        commands.insert_resource(InferenceJob {
            runner,
            control,
            seed,
            requested_samples: n_samples,
            auto_histogram_opened: false,
            requested_warmup: n_warmup,
            auto_histogram_node,
            node_extents,
            node_shapes,
            plot_refresh_elapsed: 0.1,
        });
        commands.trigger(crate::ui::editor::InspectModel);
    }
}

fn append_live_draws(
    result: &mut InferenceResult,
    draws: Vec<crate::bayesian_core::graph_checks::PosteriorValues>,
    mut selections: Option<&mut SampleSelections>,
) {
    for values in draws {
        if let Some(selections) = selections.as_deref_mut() {
            for selection in &mut selections.entries {
                if let crate::data_vis::SelectionSource::Category { node_id, data, .. } =
                    &mut selection.source
                {
                    if let Some(draw) = values.get(node_id) {
                        for (row, &class) in draw.iter().enumerate() {
                            data.counts[row * data.classes + class as usize] += 1;
                        }
                        data.draws.push(draw.clone());
                    }
                    continue;
                }
                let crate::data_vis::SelectionSource::Histogram {
                    node_id,
                    lower,
                    upper,
                } = selection.source
                else {
                    continue;
                };
                let (Some(values), Some(extents)) =
                    (values.get(&node_id), result.node_extents.get(&node_id))
                else {
                    continue;
                };
                for path in &selection.context_instance_paths {
                    if path.len() != extents.len() {
                        continue;
                    }
                    let flat = path
                        .iter()
                        .zip(extents)
                        .fold(0, |index, (axis, extent)| index * extent + axis);
                    if values.get(flat).is_some_and(|v| *v >= lower && *v <= upper) {
                        if let Some(draws) = selection.draws_by_instance.get_mut(path) {
                            draws.insert(result.n_samples);
                        } else {
                            selection.draws_by_instance.insert(
                                path.clone(),
                                std::collections::HashSet::from([result.n_samples]),
                            );
                        }
                    }
                }
            }
        }
        for (node_id, value) in values {
            result
                .samples_by_node
                .entry(node_id)
                .or_default()
                .push(value);
        }
        result.n_samples += 1;
    }
}

pub(super) fn reopen_selected_histogram(
    commands: &mut Commands,
    _selected: &Query<&GraphNode, With<Selected>>,
    view: Option<&HistogramView>,
    auto_histogram_node: Option<u32>,
    inspecting: bool,
) {
    // Returning to editing must not be undone by the next live sampling update.
    if !inspecting {
        return;
    }
    if let Some(view) = view {
        commands.trigger(OpenHistogramPanel {
            subject: view.subject,
            clear_toasts: false,
        });
        return;
    }
    if let Some(node_id) = auto_histogram_node {
        commands.trigger(OpenNodeInspection { node_id });
        return;
    }
}

fn reopen_joint_distribution(commands: &mut Commands, joint_view: Option<JointDistributionView>) {
    if let Some(joint) = joint_view {
        commands.trigger(OpenJointDistributionView {
            x_node_id: joint.x_node_id,
            y_node_id: joint.y_node_id,
        });
    }
}

/// Drains live posterior draws and completes the background task without ever
/// waiting on it from Bevy's main thread.
pub fn poll_inference_job(
    mut commands: Commands,
    mut job: Option<ResMut<InferenceJob>>,
    mut live_results: Option<ResMut<InferenceResultResource>>,
    time: Res<Time>,
    selected: Query<&GraphNode, With<Selected>>,
    view: Option<Single<&HistogramView>>,
    joint_view: Option<Single<&JointDistributionView>>,
    editor_view: Res<crate::ui::editor::EditorMode>,
    mut selections: Option<ResMut<SampleSelections>>,
) {
    let Some(job) = job.as_mut() else {
        return;
    };
    job.plot_refresh_elapsed += time.delta_secs();
    let joint_view = joint_view.as_ref().map(|joint| JointDistributionView {
        x_node_id: joint.x_node_id,
        y_node_id: joint.y_node_id,
    });

    #[cfg(not(target_arch = "wasm32"))]
    let outcome = match job
        .task
        .lock()
        .expect("inference receiver should not be poisoned")
        .try_recv()
    {
        Ok(outcome) => Some(outcome),
        Err(std::sync::mpsc::TryRecvError::Empty) => None,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            Some(Err("Inference worker ended unexpectedly.".into()))
        }
    };

    // WASM task pools are single-threaded. Drive a bounded number of complete
    // MCMC transitions here, then return to Bevy so rendering, progress, and
    // the stop button remain responsive. A single transition is the smallest
    // safe interruption point in Fugue's current MCMC API.
    #[cfg(target_arch = "wasm32")]
    let outcome = {
        const FRAME_BUDGET: Duration = Duration::from_millis(8);
        let deadline = Instant::now() + FRAME_BUDGET;
        let mut outcome = None;
        loop {
            let completed = job.control.samples_completed.load(Ordering::Relaxed);
            let paused = job.control.pause_requested.load(Ordering::Relaxed)
                || completed >= job.requested_samples;
            if paused && !job.control.cancel_requested.load(Ordering::Relaxed) {
                let (accepted, proposed) = job.runner.acceptance_counts();
                job.control.accepted.store(accepted, Ordering::Relaxed);
                job.control.proposed.store(proposed, Ordering::Relaxed);
                job.control.paused.store(true, Ordering::Relaxed);
                break;
            }
            let target = job.requested_samples;
            job.runner.extend_to(target);
            let (accepted, proposed) = job.runner.acceptance_counts();
            job.control.accepted.store(accepted, Ordering::Relaxed);
            job.control.proposed.store(proposed, Ordering::Relaxed);

            let cancelled = job.control.cancel_requested.load(Ordering::Relaxed);
            match job.runner.step(cancelled) {
                Ok(InferenceStep::Warmup { completed }) => {
                    job.control
                        .warmup_completed
                        .store(completed, Ordering::Relaxed);
                }
                Ok(InferenceStep::WarmupComplete) => {}
                Ok(InferenceStep::Sample { draw_index, values }) => {
                    job.control
                        .samples_completed
                        .store(draw_index + 1, Ordering::Relaxed);
                    job.control
                        .pending_draws
                        .lock()
                        .expect("inference draw queue should not be poisoned")
                        .push(values);
                }
                Ok(InferenceStep::Complete(result)) => {
                    outcome = Some(Ok(result));
                    break;
                }
                Err(error) => {
                    outcome = Some(Err(error));
                    break;
                }
            }
            if Instant::now() >= deadline {
                break;
            }
        }
        outcome
    };

    let discard = job.control.discard_result.load(Ordering::Relaxed);
    let pending = {
        let mut pending = job
            .control
            .pending_draws
            .lock()
            .expect("inference draw queue should not be poisoned");
        std::mem::take(&mut *pending)
    };
    let received_draws = pending.len();

    let first_draw = !job.auto_histogram_opened && received_draws > 0;
    if first_draw {
        job.auto_histogram_opened = true;
    }
    let auto_node = if first_draw && view.is_none() && joint_view.is_none() {
        job.auto_histogram_node
    } else {
        None
    };
    if !discard && received_draws > 0 {
        // The selection definition is unchanged. Keep its draw memberships live
        // without invalidating caches that already count new draws incrementally.
        if let Some(results) = live_results.as_mut() {
            append_live_draws(
                &mut results.0,
                pending,
                selections.as_mut().map(|s| s.bypass_change_detection()),
            );
        } else {
            let mut results = InferenceResult {
                seed: job.seed,
                n_samples: 0,
                n_warmup: job.requested_warmup,
                samples_by_node: HashMap::new(),
                node_extents: job.node_extents.clone(),
                node_shapes: job.node_shapes.clone(),
                #[cfg(test)]
                traces: Vec::new(),
            };
            append_live_draws(
                &mut results,
                pending,
                selections.as_mut().map(|s| s.bypass_change_detection()),
            );
            commands.insert_resource(InferenceResultResource(results));
        }
        if (first_draw || job.plot_refresh_elapsed >= 0.1) && outcome.is_none() {
            job.plot_refresh_elapsed = 0.0;
            reopen_selected_histogram(
                &mut commands,
                &selected,
                view.as_ref().map(|view| **view),
                auto_node,
                editor_view.is_analysis(),
            );
            reopen_joint_distribution(&mut commands, joint_view);
        }
    }

    if !discard {
        let completed = job.control.samples_completed.load(Ordering::Relaxed);
        let state = if completed >= job.requested_samples {
            InferenceResultState::Complete
        } else if job.control.pause_requested.load(Ordering::Relaxed) {
            InferenceResultState::Paused
        } else {
            InferenceResultState::Running
        };
        commands.insert_resource(InferenceStatusResource {
            state,
            requested_samples: job.requested_samples,
        });
    }
    let Some(outcome) = outcome else {
        return;
    };
    let discard = job.control.discard_result.load(Ordering::Relaxed);
    commands.remove_resource::<InferenceJob>();

    if discard {
        commands.remove_resource::<InferenceResultResource>();
        commands.remove_resource::<InferenceStatusResource>();
        commands.remove_resource::<SampleSelections>();
        commands.remove_resource::<PlateIndexSelections>();
        commands.trigger(CloseHistogramPanel);
        return;
    }

    match outcome {
        Ok(outcome) if outcome.result.n_samples > 0 => {
            let retained = outcome.result.n_samples;
            let completed_warmup = outcome.result.n_warmup;
            let completed_seed = outcome.result.seed;
            let state = if outcome.cancelled {
                InferenceResultState::Cancelled
            } else {
                InferenceResultState::Complete
            };
            commands.insert_resource(InferenceResultResource(outcome.result));
            commands.insert_resource(InferenceStatusResource {
                state,
                requested_samples: job.requested_samples,
            });
            reopen_selected_histogram(
                &mut commands,
                &selected,
                view.as_ref().map(|view| **view),
                auto_node,
                editor_view.is_analysis(),
            );
            reopen_joint_distribution(&mut commands, joint_view);
            let message = if state == InferenceResultState::Cancelled {
                format!(
                    "Inference cancelled after {completed_warmup} warmup steps. Keeping {retained} of {} requested posterior draws.",
                    job.requested_samples,
                )
            } else {
                format!(
                    "Inference complete: {retained} samples after {completed_warmup} warmup steps (seed {completed_seed}). Click a node for its summary."
                )
            };
            commands.trigger(ErrorToast {
                text: message,
                color: SAMPLE_COLOR,
            });
        }
        Ok(outcome) => {
            commands.remove_resource::<InferenceResultResource>();
            commands.remove_resource::<InferenceStatusResource>();
            commands.remove_resource::<SampleSelections>();
            commands.remove_resource::<PlateIndexSelections>();
            commands.trigger(CloseHistogramPanel);
            let message = if outcome.cancelled {
                "Inference cancelled before any posterior draws were retained."
            } else {
                "Inference finished without retaining posterior draws."
            };
            commands.trigger(ErrorToast {
                text: message.to_string(),
                color: SAMPLE_COLOR,
            });
        }
        Err(error) => {
            let partial_count = live_results
                .as_ref()
                .map_or(received_draws, |results| results.0.n_samples);
            commands.insert_resource(InferenceStatusResource {
                state: InferenceResultState::Failed,
                requested_samples: job.requested_samples,
            });
            if partial_count == 0 {
                commands.remove_resource::<InferenceResultResource>();
                commands.trigger(CloseHistogramPanel);
            } else {
                reopen_selected_histogram(
                    &mut commands,
                    &selected,
                    view.as_ref().map(|view| **view),
                    auto_node,
                    editor_view.is_analysis(),
                );
                reopen_joint_distribution(&mut commands, joint_view);
            }
            commands.trigger(ErrorToast {
                text: if error == WARMUP_FAILURE_WARNING {
                    error.clone()
                } else {
                    format!("Inference error after {partial_count} retained draws: {error}")
                },
                color: if error == WARMUP_FAILURE_WARNING {
                    Color::srgb(0.55, 0.30, 0.03)
                } else {
                    ERR_COLOR
                },
            });
        }
    }
}

pub fn update_inference_progress(
    job: Option<Res<InferenceJob>>,
    results: Option<Res<InferenceResultResource>>,
    status: Option<Res<InferenceStatusResource>>,
    mut panels: Query<
        (&mut Node, Has<crate::sidebar::InferenceSetup>),
        Or<(
            With<crate::sidebar::InferenceSetup>,
            With<crate::sidebar::InferenceSessionPanel>,
        )>,
    >,
    mut labels: Query<(&mut Text, &crate::sidebar::InferenceSessionText)>,
    toggles: Query<
        (Entity, Has<bevy::ui::InteractionDisabled>),
        With<crate::sidebar::SessionSamplingToggle>,
    >,
    mut commands: Commands,
) {
    let discarded = job
        .as_ref()
        .is_some_and(|j| j.control.discard_result.load(Ordering::Relaxed));
    let active = !discarded && (job.is_some() || results.is_some() || status.is_some());
    for (mut node, setup) in &mut panels {
        node.display = if setup != active {
            Display::Flex
        } else {
            Display::None
        };
    }
    let completed = job.as_ref().map_or_else(
        || results.as_ref().map_or(0, |r| r.0.n_samples),
        |j| j.control.samples_completed.load(Ordering::Relaxed),
    );
    let paused = job.as_ref().is_none_or(|j| {
        j.control.pause_requested.load(Ordering::Relaxed)
            || j.control.paused.load(Ordering::Relaxed)
            || completed >= j.requested_samples
    });
    for (mut text, kind) in &mut labels {
        let value = match kind {
            crate::sidebar::InferenceSessionText::Count => {
                let mut label = format!("{completed} samples completed");
                if let Some(job) = &job {
                    let warmup = job.control.warmup_completed.load(Ordering::Relaxed);
                    if warmup < job.requested_warmup {
                        label.push_str(&format!("\nWarmup: {warmup} / {}", job.requested_warmup));
                    }
                }
                label
            }
            crate::sidebar::InferenceSessionText::Toggle => if paused {
                "Continue sampling"
            } else {
                "Pause sampling"
            }
            .into(),
            crate::sidebar::InferenceSessionText::Acceptance => {
                let counts = job.as_ref().map(|j| {
                    (
                        j.control.accepted.load(Ordering::Relaxed),
                        j.control.proposed.load(Ordering::Relaxed),
                    )
                });
                match counts {
                    Some((accepted, proposed)) if proposed > 0 => format!(
                        "MCMC acceptance: {:.1}%",
                        100. * accepted as f64 / proposed as f64
                    ),
                    _ => "MCMC acceptance: NaN".into(),
                }
            }
        };
        if text.0 != value {
            text.0 = value;
        }
    }
    for (entity, disabled) in &toggles {
        if job.is_none() && !disabled {
            commands
                .entity(entity)
                .insert((bevy::ui::InteractionDisabled, Pickable::IGNORE));
        }
        if job.is_some() && disabled {
            commands
                .entity(entity)
                .remove::<(bevy::ui::InteractionDisabled, Pickable)>();
        }
    }
}

pub fn delete_inference_results(
    _: On<DeleteInferenceResults>,
    mut commands: Commands,
    job: Option<Res<InferenceJob>>,
    graph: Option<Res<GraphIRResource>>,
) {
    if let Some(job) = job {
        job.control.discard_result.store(true, Ordering::Relaxed);
        job.control.cancel_requested.store(true, Ordering::Relaxed);
    }
    commands.remove_resource::<InferenceJob>();
    commands.remove_resource::<InferenceResultResource>();
    commands.remove_resource::<InferenceStatusResource>();
    commands.remove_resource::<SampleSelections>();
    commands.remove_resource::<PlateIndexSelections>();
    commands.remove_resource::<crate::data_vis::categorical::CategorySelectionJobs>();
    commands.remove_resource::<crate::data_vis::joint_data::JointSelectionJobs>();
    commands.remove_resource::<crate::data_vis::InferredClassPage>();
    commands.trigger(CloseHistogramPanel);
    commands.trigger(crate::ui::editor::EditModel::Pencil);
    commands.trigger(crate::sidebar::SetInferenceControlsEnabled(graph.is_some()));
}

fn parse_positive_count(text: &EditableText, label: &str) -> Result<usize, String> {
    let value = parse_count(text, label)?;
    if value == 0 {
        Err(format!("{label} must be greater than zero"))
    } else {
        Ok(value)
    }
}

fn parse_count(text: &EditableText, label: &str) -> Result<usize, String> {
    text.value()
        .to_string()
        .trim()
        .parse::<usize>()
        .map_err(|_| format!("{label} must be a non-negative whole number"))
}

#[cfg(test)]
#[path = "tests/inference.rs"]
mod tests;
