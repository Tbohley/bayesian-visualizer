//! Shared posterior arrays and fixed observations for memory-bounded joint plots.
use super::*;
use crate::bayesian_core::{CompiledGraph, InferenceResult, NodeIR, Value};
use std::sync::Arc;

#[derive(Clone)]
enum AxisValues {
    Posterior(Vec<Arc<[f64]>>),
    Fixed(Vec<f64>),
}
#[derive(Clone)]
pub(super) struct JointAxis {
    pub id: u32,
    pub plates: Vec<u32>,
    extents: Vec<usize>,
    values: AxisValues,
    pub observed_column: Option<String>,
    pub observed_owner: Option<u32>,
}
impl JointAxis {
    fn new(graph: &CompiledGraph, results: &InferenceResult, id: u32) -> Result<Self, String> {
        let shape = graph
            .node_shapes()
            .get(&id)
            .ok_or("Joint variable was not found")?;
        if !matches!(shape.value_type, crate::bayesian_core::ValueType::Scalar(_)) {
            return Err("Joint plots require scalar variables or scalar observations".into());
        }
        let plates = shape.plate_ids.clone();
        let extents = shape.plate_extents.clone();
        let rows = extents.iter().product::<usize>();
        let (values, observed_column, observed_owner) = if let Some(draws) =
            results.samples_by_node.get(&id)
        {
            if draws.iter().any(|draw| draw.len() != rows) {
                return Err("Invalid joint sample dimensions".into());
            }
            (AxisValues::Posterior(draws.clone()), None, None)
        } else if let Some((owner, plate, column)) = graph
            .graph()
            .plates
            .iter()
            .find_map(|(&owner, plate)| Some((owner, plate, plate.mapping.get(&id)?)))
        {
            let data = plate
                .data
                .get(column)
                .ok_or("Observed data column was not found")?;
            let axis = plates
                .iter()
                .position(|&p| p == owner)
                .ok_or("Observation is outside its owner plate")?;
            let fixed = (0..rows)
                .map(|row| data[unflatten_path(row, &extents)[axis]])
                .collect();
            (AxisValues::Fixed(fixed), Some(column.clone()), Some(owner))
        } else {
            let value = match graph.graph().nodes.get(&id) {
                Some(NodeIR::Scalar { value }) => *value,
                Some(NodeIR::Constant {
                    value: Value::Real(value),
                }) => *value,
                Some(NodeIR::Constant {
                    value: Value::Integer(value),
                }) => *value as f64,
                _ => return Err("This variable has no retained samples or observed data".into()),
            };
            (AxisValues::Fixed(vec![value; rows]), None, None)
        };
        Ok(Self {
            id,
            plates,
            extents,
            values,
            observed_column,
            observed_owner,
        })
    }
    pub fn value(&self, draw: usize, row: usize) -> f64 {
        match &self.values {
            AxisValues::Posterior(draws) => draws[draw][row],
            AxisValues::Fixed(values) => values[row],
        }
    }
    pub fn histogram(&self, graph: &GraphIRResource, bins: usize) -> Result<Histogram, String> {
        if super::categorical::category_count(graph, self.id).is_some() {
            let mut histogram = node_histogram(
                Some(graph),
                self.id,
                &[PosteriorSample {
                    draw_index: 0,
                    value: 0.,
                }],
                bins,
            )?;
            for bin in &mut histogram.bins {
                bin.count = 0.;
            }
            histogram.max_count = 0.;
            return Ok(histogram);
        }
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut visit = |value: f64| -> Result<(), String> {
            if !value.is_finite() {
                return Err("Joint values must be finite".into());
            }
            min = min.min(value);
            max = max.max(value);
            Ok(())
        };
        match &self.values {
            AxisValues::Posterior(draws) => {
                for draw in draws {
                    for &value in draw.iter() {
                        visit(value)?;
                    }
                }
            }
            AxisValues::Fixed(values) => {
                for &value in values {
                    visit(value)?;
                }
            }
        }
        let mut histogram = node_histogram(
            Some(graph),
            self.id,
            &[
                PosteriorSample {
                    draw_index: 0,
                    value: min,
                },
                PosteriorSample {
                    draw_index: 1,
                    value: max,
                },
            ],
            bins,
        )?;
        for bin in &mut histogram.bins {
            bin.count = 0.;
        }
        histogram.max_count = 0.;
        Ok(histogram)
    }
    fn identity(&self) -> Self {
        let values = match &self.values {
            AxisValues::Posterior(draws) => {
                AxisValues::Posterior(draws.first().cloned().into_iter().collect())
            }
            AxisValues::Fixed(values) => AxisValues::Fixed(values.clone()),
        };
        Self {
            id: self.id,
            plates: self.plates.clone(),
            extents: self.extents.clone(),
            values,
            observed_column: self.observed_column.clone(),
            observed_owner: self.observed_owner,
        }
    }
    fn anchor(&self) -> Option<Arc<[f64]>> {
        match &self.values {
            AxisValues::Posterior(draws) => draws.first().cloned(),
            _ => None,
        }
    }
    fn same_source(&self, other: &Self) -> bool {
        if self.id != other.id || self.plates != other.plates || self.extents != other.extents {
            return false;
        }
        match (&self.values, &other.values) {
            (AxisValues::Posterior(a), AxisValues::Posterior(b)) => match (a.first(), b.first()) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            },
            (AxisValues::Fixed(a), AxisValues::Fixed(b)) => a == b,
            _ => false,
        }
    }
    fn current(&self, results: &InferenceResult) -> bool {
        self.anchor().is_none_or(|anchor| {
            results
                .samples_by_node
                .get(&self.id)
                .and_then(|d| d.first())
                .is_some_and(|first| Arc::ptr_eq(&anchor, first))
        })
    }
}

#[derive(Clone)]
pub(super) struct JointData {
    pub x: JointAxis,
    pub y: JointAxis,
    pub plate_ids: Vec<u32>,
    pub paths: Vec<Vec<usize>>,
    rows: Vec<(usize, usize)>,
    pub draws: usize,
}
impl JointData {
    pub fn new(
        graph: &GraphIRResource,
        results: &InferenceResult,
        x: u32,
        y: u32,
    ) -> Result<Self, String> {
        if results.n_samples == 0 {
            return Err("There are no retained posterior draws yet".into());
        }
        let x = JointAxis::new(&graph.0, results, x)?;
        let y = JointAxis::new(&graph.0, results, y)?;
        let mut plate_ids = x.plates.clone();
        plate_ids.extend(y.plates.iter().filter(|p| !x.plates.contains(p)).copied());
        let extents = plate_ids
            .iter()
            .map(|id| graph.0.graph().plates[id].n)
            .collect::<Vec<_>>();
        let count = extents
            .iter()
            .try_fold(1usize, |a, b| a.checked_mul(*b))
            .ok_or("Too many joint plate combinations")?;
        let paths = (0..count)
            .map(|row| unflatten_path(row, &extents))
            .collect::<Vec<_>>();
        let project = |axis: &JointAxis, path: &[usize]| {
            axis.plates
                .iter()
                .zip(&axis.extents)
                .fold(0, |index, (plate, extent)| {
                    index * extent + path[plate_ids.iter().position(|p| p == plate).unwrap()]
                })
        };
        let rows = paths
            .iter()
            .map(|path| (project(&x, path), project(&y, path)))
            .collect();
        let draws = [&x, &y]
            .iter()
            .fold(results.n_samples, |count, axis| match &axis.values {
                AxisValues::Posterior(draws) => count.min(draws.len()),
                _ => count,
            });
        if draws == 0 {
            return Err("These variables have no posterior draws in common".into());
        }
        Ok(Self {
            x,
            y,
            plate_ids,
            paths,
            rows,
            draws,
        })
    }
    pub fn values(&self, context: usize, draw: usize) -> (f64, f64) {
        let (x, y) = self.rows[context];
        (self.x.value(draw, x), self.y.value(draw, y))
    }
    pub fn current(&self, results: &InferenceResult) -> bool {
        self.x.current(results) && self.y.current(results)
    }
}
fn unflatten_path(mut row: usize, extents: &[usize]) -> Vec<usize> {
    let mut path = vec![0; extents.len()];
    for (axis, &extent) in extents.iter().enumerate().rev() {
        path[axis] = row % extent;
        row /= extent;
    }
    path
}

#[derive(Default)]
pub(crate) struct JointCountCache(Option<JointCounts>);
struct JointCounts {
    x_source: JointAxis,
    y_source: JointAxis,
    x_domain: HistogramDomain,
    y_domain: HistogramDomain,
    x_bins: usize,
    y_bins: usize,
    processed: usize,
    selected_processed: usize,
    revision: (u32, u32),
    counts: Vec<usize>,
    selected: Vec<usize>,
    row_classes: Vec<usize>,
    moments: Vec<[super::selection_stats::SelectionMoments; 2]>,
    selected_moments: [super::selection_stats::SelectionMoments; 2],
}
pub(super) struct JointSummary {
    pub selected_moments: [super::selection_stats::SelectionMoments; 2],
    pub category_counts: Option<Vec<u64>>,
    pub counts: Vec<usize>,
    pub selected: Vec<usize>,
    pub x: Histogram,
    pub y: Histogram,
    pub inferred_rows: Vec<InferredClassRow>,
}

pub(super) struct InferredClassRow {
    pub row: usize,
    pub value: f64,
    pub probabilities: Vec<f64>,
}
impl JointCountCache {
    pub(super) fn summarize(
        &mut self,
        data: &JointData,
        mut x: Histogram,
        mut y: Histogram,
        selections: Option<&SampleSelections>,
        plates: Option<&PlateIndexSelections>,
        revision: (u32, u32),
    ) -> JointSummary {
        let nx = x.bins.len();
        let ny = y.bins.len();
        let per_point = data.x.observed_owner.is_some() && y.kind == HistogramKind::Categorical;
        let reset = self.0.as_ref().is_none_or(|c| {
            !c.x_source.same_source(&data.x)
                || !c.y_source.same_source(&data.y)
                || c.x_domain != x.domain
                || c.y_domain != y.domain
                || c.x_bins != nx
                || c.y_bins != ny
                || c.processed > data.draws
        });
        if reset {
            self.0 = Some(JointCounts {
                x_source: data.x.identity(),
                y_source: data.y.identity(),
                x_domain: x.domain,
                y_domain: y.domain,
                x_bins: nx,
                y_bins: ny,
                processed: 0,
                selected_processed: 0,
                revision,
                moments: vec![Default::default(); nx * ny],
                selected_moments: Default::default(),
                counts: vec![0; nx * ny],
                selected: vec![0; nx * ny],
                row_classes: if per_point {
                    vec![0; data.paths.len() * ny]
                } else {
                    Vec::new()
                },
            });
        }
        let cache = self.0.as_mut().unwrap();
        // Cache identities retain one draw, so closing the view and deleting
        // results can release the rest of the posterior immediately.
        if cache.revision != revision {
            cache.selected.fill(0);
            cache.selected_moments = Default::default();
            cache.selected_processed = 0;
            cache.revision = revision;
        }
        let has_selection = selections.is_some_and(|s| !s.entries.is_empty())
            || plates.is_some_and(|s| !s.ranges_by_plate.is_empty());
        let class_filter = selections.filter(|s| !s.entries.is_empty() && s.entries.iter().all(|e| matches!(&e.source, SelectionSource::Category { node_id, .. } if *node_id == data.y.id)) && plates.is_none_or(|p| p.ranges_by_plate.is_empty()));
        let start = if has_selection && class_filter.is_none() {
            cache.processed.min(cache.selected_processed)
        } else {
            cache.processed
        };
        let matchers = if has_selection {
            data.paths
                .iter()
                .map(|path| row_selection(selections, plates, &data.plate_ids, path))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        for draw in start..data.draws {
            for context in 0..data.paths.len() {
                let (a, b) = data.values(context, draw);
                let ix = ((a - x.domain.min) / (x.domain.max - x.domain.min) * nx as f64).floor()
                    as usize;
                let iy = ((b - y.domain.min) / (y.domain.max - y.domain.min) * ny as f64).floor()
                    as usize;
                let index = iy.min(ny - 1) * nx + ix.min(nx - 1);
                if draw >= cache.processed {
                    cache.counts[index] += 1;
                    cache.moments[index][0].add(a, 1.);
                    cache.moments[index][1].add(b, 1.);
                    if per_point {
                        cache.row_classes[context * ny + iy.min(ny - 1)] += 1;
                    }
                }
                if has_selection
                    && class_filter.is_none()
                    && draw >= cache.selected_processed
                    && matchers[context].weight(draw) > 0.
                {
                    cache.selected[index] += 1;
                    cache.selected_moments[0].add(a, 1.);
                    cache.selected_moments[1].add(b, 1.);
                }
            }
        }
        cache.processed = data.draws;
        cache.selected_processed = data.draws;
        if let Some(filter) = class_filter {
            cache.selected_moments = Default::default();
            for class in 0..ny {
                let included = filter.entries.iter().any(|e| matches!(&e.source, SelectionSource::Category { class: c, .. } if *c == class));
                for ix in 0..nx {
                    if included {
                        for axis in 0..2 {
                            cache.selected_moments[axis]
                                .merge(cache.moments[class * nx + ix][axis]);
                        }
                    }
                    cache.selected[class * nx + ix] = if included {
                        cache.counts[class * nx + ix]
                    } else {
                        0
                    };
                }
            }
        }
        for iy in 0..ny {
            for ix in 0..nx {
                x.bins[ix].count += cache.counts[iy * nx + ix] as f64;
                y.bins[iy].count += cache.counts[iy * nx + ix] as f64;
            }
        }
        x.max_count = x.bins.iter().map(|b| b.count).fold(0., f64::max);
        y.max_count = y.bins.iter().map(|b| b.count).fold(0., f64::max);
        let inferred_rows = if let Some(owner) = data.x.observed_owner.filter(|_| per_point) {
            let axis = data.plate_ids.iter().position(|&id| id == owner).unwrap();
            let count = data
                .paths
                .iter()
                .map(|path| path[axis])
                .max()
                .map_or(0, |n| n + 1);
            let mut classes = vec![vec![0usize; ny]; count];
            let mut values = vec![0.; count];
            for (context, path) in data.paths.iter().enumerate() {
                let row = path[axis];
                values[row] = data.values(context, 0).0;
                for class in 0..ny {
                    classes[row][class] += cache.row_classes[context * ny + class];
                }
            }
            classes
                .into_iter()
                .enumerate()
                .map(|(row, counts)| {
                    let total = counts.iter().sum::<usize>() as f64;
                    InferredClassRow {
                        row,
                        value: values[row],
                        probabilities: counts
                            .into_iter()
                            .map(|n| if total > 0. { n as f64 / total } else { 0. })
                            .collect(),
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        JointSummary {
            selected_moments: cache.selected_moments,
            category_counts: (per_point && data.plate_ids == data.y.plates)
                .then(|| cache.row_classes.iter().map(|n| *n as u64).collect()),
            counts: cache.counts.clone(),
            selected: cache.selected.clone(),
            x,
            y,
            inferred_rows,
        }
    }
}

pub(crate) fn joint_node_available(
    results: &InferenceResult,
    graph: Option<&GraphIRResource>,
    id: u32,
) -> bool {
    results.node_extents.contains_key(&id)
        || graph.is_some_and(|graph| {
            graph.0.graph().plates.values().any(|plate| {
                plate
                    .mapping
                    .get(&id)
                    .is_some_and(|column| plate.data.contains_key(column))
            }) || matches!(
                graph.0.graph().nodes.get(&id),
                Some(NodeIR::Scalar { .. } | NodeIR::Constant { .. })
            )
        })
}

struct PolygonWork {
    data: JointData,
    x_domain: HistogramDomain,
    y_domain: HistogramDomain,
    polygon: Vec<Vec2>,
    selected: Vec<HashSet<usize>>,
}
impl PolygonWork {
    fn new(plot: &JointPlot, polygon: Vec<Vec2>) -> Self {
        Self {
            data: plot.data.clone(),
            x_domain: plot.x_domain,
            y_domain: plot.y_domain,
            polygon,
            selected: vec![HashSet::new(); plot.data.paths.len()],
        }
    }
    fn advance(&mut self, start: usize, end: usize) {
        for context in 0..self.data.paths.len() {
            for draw in start..end {
                let (x, y) = self.data.values(context, draw);
                let normalized = Vec2::new(
                    self.x_domain.fraction_for_value(x),
                    1. - self.y_domain.fraction_for_value(y),
                );
                if point_in_polygon(normalized, &self.polygon) {
                    self.selected[context].insert(draw);
                }
            }
        }
    }
    fn finish(self) -> SampleSelection {
        SampleSelection {
            source: SelectionSource::Joint {
                x_node_id: self.data.x.id,
                y_node_id: self.data.y.id,
                polygon: self.polygon,
            },
            context_plate_ids: self.data.plate_ids,
            context_instance_paths: self.data.paths.clone(),
            draws_by_instance: self
                .data
                .paths
                .into_iter()
                .zip(self.selected)
                .filter(|(_, draws)| !draws.is_empty())
                .collect(),
        }
    }
}
struct JointSelectionJob {
    data: JointData,
    task: bevy::tasks::Task<SampleSelection>,
}
#[derive(Resource, Default)]
pub(crate) struct JointSelectionJobs(Vec<JointSelectionJob>);
impl JointSelectionJobs {
    pub(super) fn is_pending(&self) -> bool {
        !self.0.is_empty()
    }
}

pub(super) fn select_joint_polygon(
    commands: &mut Commands,
    plot: &JointPlot,
    polygon: Vec<Vec2>,
    selections: &mut SampleSelections,
) {
    // A band containing entire classes of fixed observations is exactly a
    // category predicate. Reuse row counts instead of visiting retained draws.
    if let (Some(counts), AxisValues::Posterior(draws)) =
        (&plot.category_counts, &plot.data.y.values)
    {
        let classes = counts.len() / plot.data.paths.len().max(1);
        let mut chosen = Vec::new();
        let mut whole = true;
        for class in 0..classes {
            let y = 1. - plot.y_domain.fraction_for_value(class as f64);
            let matches = |context| {
                point_in_polygon(
                    Vec2::new(
                        plot.x_domain
                            .fraction_for_value(plot.data.values(context, 0).0),
                        y,
                    ),
                    &polygon,
                )
            };
            let included = matches(0);
            if (1..plot.data.paths.len()).any(|context| matches(context) != included) {
                whole = false;
                break;
            }
            if included {
                chosen.push(class);
            }
        }
        if whole && !chosen.is_empty() {
            for class in chosen {
                if selections.entries.iter().any(|e| matches!(&e.source, SelectionSource::Category { node_id, class: c, .. } if *node_id == plot.y_node_id && *c == class)) { continue; }
                selections.entries.push(SampleSelection {
                    source: SelectionSource::Category {
                        node_id: plot.y_node_id,
                        class,
                        data: super::categorical::CategoryData {
                            classes,
                            counts: counts.clone(),
                            draws: draws.clone(),
                            extents: plot.data.y.extents.clone(),
                        },
                    },
                    context_plate_ids: plot.data.plate_ids.clone(),
                    context_instance_paths: plot.data.paths.clone(),
                    draws_by_instance: HashMap::new(),
                });
            }
            return;
        }
    }
    let mut work = PolygonWork::new(plot, polygon);
    if plot.data.draws.saturating_mul(plot.data.paths.len()) <= 100_000 {
        work.advance(0, plot.data.draws);
        let selection = work.finish();
        if !selection.draws_by_instance.is_empty() {
            selections.entries.push(selection);
        }
        return;
    }
    let data = work.data.clone();
    let task = bevy::tasks::AsyncComputeTaskPool::get().spawn(async move {
        for start in (0..work.data.draws).step_by(1024) {
            let end = (start + 1024).min(work.data.draws);
            work.advance(start, end);
            bevy::tasks::futures_lite::future::yield_now().await;
        }
        work.finish()
    });
    commands.queue(move |world: &mut World| {
        if !world.contains_resource::<JointSelectionJobs>() {
            world.insert_resource(JointSelectionJobs::default());
        }
        world
            .resource_mut::<JointSelectionJobs>()
            .0
            .push(JointSelectionJob { data, task });
    });
}

pub fn poll_joint_selections(
    jobs: Option<ResMut<JointSelectionJobs>>,
    selections: Option<ResMut<SampleSelections>>,
    results: Option<Res<InferenceResultResource>>,
    view: Option<Single<&HistogramView>>,
    joint: Option<Single<&JointDistributionView>>,
    mut commands: Commands,
) {
    let Some(mut jobs) = jobs else {
        return;
    };
    let Some(mut selections) = selections else {
        jobs.0.clear();
        return;
    };
    let mut updated = false;
    jobs.0.retain_mut(|job| {
        if !results
            .as_ref()
            .is_some_and(|results| job.data.current(&results.0))
        {
            return false;
        }
        if let Some(selection) = bevy::tasks::futures::check_ready(&mut job.task) {
            // Publish only complete selections. Pending work is not an empty
            // committed selection and must never clear the linked plots.
            if !selection.draws_by_instance.is_empty() {
                selections.entries.push(selection);
            }
            updated = true;
            false
        } else {
            true
        }
    });
    if updated {
        if let Some(view) = view {
            reopen_histogram(&mut commands, &view);
        }
        if let Some(joint) = joint {
            commands.trigger(OpenJointDistributionView {
                x_node_id: joint.x_node_id,
                y_node_id: joint.y_node_id,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bayesian_core::{GraphIR, ParamIR, PlateIR};

    fn fixture(
        values: Vec<f64>,
        draws: Vec<Vec<f64>>,
        overlap: bool,
    ) -> (GraphIRResource, InferenceResult) {
        let mut graph = GraphIR::new();
        graph.nodes.insert(1, NodeIR::Scalar { value: 0. });
        graph.nodes.insert(2, NodeIR::Scalar { value: 1. });
        graph.nodes.insert(
            3,
            NodeIR::Constant {
                value: Value::RealVector(vec![0.5, 0.5].into()),
            },
        );
        graph.nodes.insert(
            4,
            NodeIR::Random {
                dist_type: "Categorical".into(),
                params: vec![ParamIR { from_node: 3 }],
            },
        );
        for id in [5, 6] {
            graph.nodes.insert(
                id,
                NodeIR::Random {
                    dist_type: "Normal".into(),
                    params: vec![ParamIR { from_node: 1 }, ParamIR { from_node: 2 }],
                },
            );
        }
        graph.plates.insert(
            9,
            PlateIR {
                id: 9,
                n: values.len(),
                nodes: vec![4, 5],
                plates: vec![],
                data: HashMap::from([("x".into(), values)]),
                mapping: HashMap::from([(5, "x".into())]),
            },
        );
        if overlap {
            graph.plates.insert(
                10,
                PlateIR {
                    id: 10,
                    n: 2,
                    nodes: vec![4, 5],
                    plates: vec![],
                    data: HashMap::new(),
                    mapping: HashMap::new(),
                },
            );
        }
        let compiled = graph.compile().unwrap();
        let n = draws.len();
        let results = InferenceResult {
            seed: 1,
            n_samples: n,
            n_warmup: 0,
            samples_by_node: HashMap::from([
                (4, draws.into_iter().map(|draw| Arc::from(draw)).collect()),
                (
                    6,
                    (0..n)
                        .map(|draw| Arc::from(vec![draw as f64 + 0.25]))
                        .collect(),
                ),
            ]),
            node_extents: compiled.posterior_node_extents(),
            node_shapes: compiled.node_shapes().clone(),
            traces: vec![],
        };
        (GraphIRResource(compiled), results)
    }

    #[test]
    fn observed_values_pair_with_classes_by_row_and_draw_and_count_incrementally() {
        let (graph, mut results) = fixture(
            vec![-2., 0., 2.],
            vec![vec![0., 1., 1.], vec![1., 1., 0.]],
            false,
        );
        assert!(!results.samples_by_node.contains_key(&5));
        assert!(joint_node_available(&results, Some(&graph), 5));
        let data = JointData::new(&graph, &results, 5, 4).unwrap();
        assert_eq!(data.paths, vec![vec![0], vec![1], vec![2]]);
        assert_eq!(data.values(0, 0), (-2., 0.));
        assert_eq!(data.values(0, 1), (-2., 1.));
        assert_eq!(data.values(2, 1), (2., 0.));
        let mut cache = JointCountCache::default();
        let summarize = |cache: &mut JointCountCache, data: &JointData| {
            cache.summarize(
                data,
                data.x.histogram(&graph, 3).unwrap(),
                data.y.histogram(&graph, 20).unwrap(),
                None,
                None,
                (0, 0),
            )
        };
        let summary = summarize(&mut cache, &data);
        assert_eq!(summary.counts, vec![1, 0, 1, 1, 2, 1]);
        assert_eq!(summary.inferred_rows.len(), 3);
        assert_eq!(summary.inferred_rows[0].value, -2.);
        assert_eq!(summary.inferred_rows[0].probabilities, vec![0.5, 0.5]);
        assert_eq!(summary.inferred_rows[1].probabilities, vec![0., 1.]);
        assert_eq!(summary.inferred_rows[2].probabilities, vec![0.5, 0.5]);
        assert_eq!(
            summary.x.bins.iter().map(|b| b.count).collect::<Vec<_>>(),
            vec![2., 2., 2.]
        );
        assert_eq!(
            summary.y.bins.iter().map(|b| b.count).collect::<Vec<_>>(),
            vec![2., 4.]
        );
        assert_eq!(summarize(&mut cache, &data).counts, summary.counts);
        results
            .samples_by_node
            .get_mut(&4)
            .unwrap()
            .push(Arc::from(vec![0., 0., 0.]));
        results
            .samples_by_node
            .get_mut(&6)
            .unwrap()
            .push(Arc::from(vec![2.25]));
        results.n_samples += 1;
        let data = JointData::new(&graph, &results, 5, 4).unwrap();
        let summary = summarize(&mut cache, &data);
        assert_eq!(summary.counts, vec![2, 1, 2, 1, 2, 1]);
        assert_eq!(
            summary.inferred_rows[0].probabilities,
            vec![2. / 3., 1. / 3.]
        );
        assert_eq!(
            summary.inferred_rows[1].probabilities,
            vec![1. / 3., 2. / 3.]
        );
    }

    #[test]
    fn observed_owner_axis_broadcasts_across_other_plate_axes_without_crossing_rows() {
        let (graph, results) = fixture(vec![-2., 0., 2.], vec![vec![0., 1., 1., 0., 1., 1.]], true);
        let data = JointData::new(&graph, &results, 5, 4).unwrap();
        assert_eq!(data.plate_ids, vec![9, 10]);
        assert_eq!(
            (0..6).map(|row| data.values(row, 0).0).collect::<Vec<_>>(),
            vec![-2., -2., 0., 0., 2., 2.]
        );
        let mut selected = PlateIndexSelections::default();
        selected.union(10, 1, 1);
        let summary = JointCountCache::default().summarize(
            &data,
            data.x.histogram(&graph, 3).unwrap(),
            data.y.histogram(&graph, 20).unwrap(),
            None,
            Some(&selected),
            (0, 1),
        );
        assert_eq!(summary.counts.iter().sum::<usize>(), 6);
        assert_eq!(summary.selected.iter().sum::<usize>(), 3);
        assert_eq!(summary.inferred_rows.len(), 3);
        assert_eq!(summary.inferred_rows[0].probabilities, vec![0.5, 0.5]);
        assert_eq!(summary.inferred_rows[1].probabilities, vec![0.5, 0.5]);
        assert_eq!(summary.inferred_rows[2].probabilities, vec![0., 1.]);
    }

    #[test]
    fn class_selection_links_observed_rows_by_probability_and_tracks_new_draws() {
        use super::super::*;
        let (_, mut results) = fixture(
            vec![-2., -2., 2.],
            vec![vec![0., 0., 1.], vec![0., 1., 1.]],
            false,
        );
        let observations = [-2., -2., 2.]
            .into_iter()
            .enumerate()
            .map(|(draw_index, value)| PosteriorSample { draw_index, value })
            .collect::<Vec<_>>();
        let mut selections = SampleSelections {
            entries: vec![SampleSelection {
                source: SelectionSource::Histogram {
                    node_id: 4,
                    lower: -0.5,
                    upper: 0.5,
                },
                context_plate_ids: vec![9],
                context_instance_paths: vec![vec![0], vec![1], vec![2]],
                draws_by_instance: HashMap::from([
                    (vec![0], HashSet::from([0, 1])),
                    (vec![1], HashSet::from([0])),
                ]),
            }],
        };
        let mut cache = ObservedLinkCache::default();
        let linked = cache.samples(&observations, 9, Some(&selections), None, Some(&results), 1);
        assert_eq!(
            linked
                .iter()
                .map(|s| (s.value, s.weight))
                .collect::<Vec<_>>(),
            vec![(-2., 1.), (-2., 0.5)]
        );
        // Continue with the same selection definition and a new draw.
        results
            .samples_by_node
            .get_mut(&4)
            .unwrap()
            .push(Arc::from(vec![1., 0., 1.]));
        results.n_samples += 1;
        selections.entries[0]
            .draws_by_instance
            .get_mut(&vec![1])
            .unwrap()
            .insert(2);
        let linked = cache.samples(&observations, 9, Some(&selections), None, Some(&results), 1);
        assert_eq!(
            linked.iter().map(|s| s.weight).collect::<Vec<_>>(),
            vec![2. / 3., 2. / 3.]
        );
        let mut plates = PlateIndexSelections::default();
        plates.union(9, 2, 2);
        let linked = cache.samples(
            &observations,
            9,
            Some(&selections),
            Some(&plates),
            Some(&results),
            1,
        );
        assert_eq!(
            linked.iter().map(|s| s.weight).collect::<Vec<_>>(),
            vec![2. / 3., 2. / 3., 1.]
        );
        // A changed class selection must reset the cached membership.
        selections.entries[0].draws_by_instance =
            HashMap::from([(vec![2], HashSet::from([0, 1, 2]))]);
        let linked = cache.samples(&observations, 9, Some(&selections), None, Some(&results), 2);
        assert_eq!(
            linked
                .iter()
                .map(|s| (s.value, s.weight))
                .collect::<Vec<_>>(),
            vec![(2., 1.)]
        );
    }

    #[test]
    fn brushing_observations_selects_distinct_source_rows_including_equal_values() {
        use super::super::*;
        let plot = HistogramPlot {
            kind: HistogramKind::Continuous,
            domain: HistogramDomain { min: -3., max: 3. },
            bins: vec![],
            highlighted_bins: None,
            samples: [-2., -2., 2.]
                .into_iter()
                .enumerate()
                .map(|(instance, value)| HistogramSample {
                    instance,
                    draw_index: instance,
                    value,
                })
                .collect(),
            instance_paths: vec![vec![0], vec![1], vec![2]],
            plate_ids: vec![9],
            subject: HistogramSubject::ObservedData(5),
        };
        let mut selected = PlateIndexSelections::default();
        select_observed_interval(&plot, -3., 0., &mut selected, false);
        assert!(selected.contains(9, 0) && selected.contains(9, 1));
        assert!(!selected.contains(9, 2));
        let (graph, results) = fixture(vec![-2., -2., 2.], vec![vec![0., 1., 1.]], false);
        let data = JointData::new(&graph, &results, 5, 4).unwrap();
        let summary = JointCountCache::default().summarize(
            &data,
            data.x.histogram(&graph, 3).unwrap(),
            data.y.histogram(&graph, 20).unwrap(),
            None,
            Some(&selected),
            (0, 1),
        );
        assert_eq!(summary.selected.iter().sum::<usize>(), 2);
        select_observed_interval(&plot, -3., 0., &mut selected, true);
        assert!(!selected.contains(9, 0) && !selected.contains(9, 1));
    }

    #[test]
    fn categorical_pairs_with_continuous_latents_and_other_categorical_axes() {
        let (graph, results) = fixture(vec![-2., 2.], vec![vec![0., 1.], vec![1., 0.]], false);
        let data = JointData::new(&graph, &results, 6, 4).unwrap();
        assert_eq!(data.values(1, 0), (0.25, 1.));
        assert_eq!(data.values(1, 1), (1.25, 0.));
        let summary = JointCountCache::default().summarize(
            &data,
            data.x.histogram(&graph, 5).unwrap(),
            data.y.histogram(&graph, 20).unwrap(),
            None,
            None,
            (0, 0),
        );
        assert_eq!(summary.counts.len(), 10);
        assert_eq!(summary.counts.iter().sum::<usize>(), 4);
        let data = JointData::new(&graph, &results, 4, 4).unwrap();
        let summary = JointCountCache::default().summarize(
            &data,
            data.x.histogram(&graph, 20).unwrap(),
            data.y.histogram(&graph, 20).unwrap(),
            None,
            None,
            (0, 0),
        );
        assert_eq!(summary.counts, vec![2, 0, 0, 2]);
        let mut ir = graph.0.graph().clone();
        ir.nodes.insert(
            8,
            NodeIR::Constant {
                value: Value::RealVector(vec![0.2, 0.3, 0.5].into()),
            },
        );
        ir.nodes.insert(
            7,
            NodeIR::Random {
                dist_type: "Categorical".into(),
                params: vec![ParamIR { from_node: 8 }],
            },
        );
        ir.plates.get_mut(&9).unwrap().nodes.push(7);
        let graph = GraphIRResource(ir.compile().unwrap());
        let mut results = results;
        results.node_shapes = graph.0.node_shapes().clone();
        results.node_extents = graph.0.posterior_node_extents();
        results
            .samples_by_node
            .insert(7, vec![Arc::from(vec![2., 1.]), Arc::from(vec![0., 2.])]);
        let data = JointData::new(&graph, &results, 4, 7).unwrap();
        let summary = JointCountCache::default().summarize(
            &data,
            data.x.histogram(&graph, 20).unwrap(),
            data.y.histogram(&graph, 20).unwrap(),
            None,
            None,
            (0, 0),
        );
        assert_eq!(summary.counts, vec![0, 1, 0, 1, 2, 0]);
    }

    #[test]
    fn joint_lasso_retains_exact_row_and_draw_ids_for_linked_histograms() {
        let (graph, results) = fixture(
            vec![-2., 0., 2.],
            vec![vec![0., 1., 1.], vec![1., 1., 0.]],
            false,
        );
        let data = JointData::new(&graph, &results, 5, 4).unwrap();
        let plot = JointPlot {
            x_node_id: 5,
            y_node_id: 4,
            x_domain: HistogramDomain { min: -2., max: 2. },
            y_domain: HistogramDomain {
                min: -0.5,
                max: 1.5,
            },
            data,
            category_counts: None,
        };
        let mut work = PolygonWork::new(
            &plot,
            vec![
                Vec2::new(-0.1, 0.55),
                Vec2::new(0.25, 0.55),
                Vec2::new(0.25, 1.1),
                Vec2::new(-0.1, 1.1),
            ],
        );
        work.advance(0, 2);
        let selection = work.finish();
        assert_eq!(
            selection.draws_by_instance,
            HashMap::from([(vec![0], HashSet::from([0]))])
        );
        let selected = linked_samples_for_selections(
            &results.samples_for_node(4).unwrap(),
            Some(&SampleSelections {
                entries: vec![selection],
            }),
            None,
            &[9],
        );
        assert_eq!(
            selected,
            vec![WeightedSample {
                value: 0.,
                weight: 1.
            }]
        );
    }

    #[test]
    fn thirty_million_joint_pairs_use_only_a_rectangular_count_grid() {
        let (graph, mut results) = fixture(
            (0..200).map(|row| row as f64).collect(),
            vec![(0..200).map(|row| (row % 2) as f64).collect()],
            false,
        );
        let first = results.samples_by_node[&4][0].clone();
        let global = results.samples_by_node[&6][0].clone();
        results.samples_by_node.insert(4, vec![first; 150_000]);
        results.samples_by_node.insert(6, vec![global; 150_000]);
        results.n_samples = 150_000;
        let data = JointData::new(&graph, &results, 5, 4).unwrap();
        let mut cache = JointCountCache::default();
        let start = std::time::Instant::now();
        let summary = cache.summarize(
            &data,
            data.x.histogram(&graph, 20).unwrap(),
            data.y.histogram(&graph, 20).unwrap(),
            None,
            None,
            (0, 0),
        );
        let first = start.elapsed();
        assert_eq!(summary.counts.len(), 40);
        match &cache.0.as_ref().unwrap().y_source.values {
            AxisValues::Posterior(draws) => assert_eq!(draws.len(), 1),
            _ => panic!("expected a shared categorical source identity"),
        }
        assert_eq!(summary.counts.iter().sum::<usize>(), 30_000_000);
        let start = std::time::Instant::now();
        assert_eq!(
            cache
                .summarize(
                    &data,
                    data.x.histogram(&graph, 20).unwrap(),
                    data.y.histogram(&graph, 20).unwrap(),
                    None,
                    None,
                    (0, 0)
                )
                .counts,
            summary.counts
        );
        eprintln!(
            "30M joint pairs: first {first:?}; cached {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn rendered_joint_view_uses_one_heatmap_row_per_category() {
        let (graph, results) = fixture(
            vec![-2., 0., 2.],
            vec![vec![0., 1., 1.], vec![1., 1., 0.]],
            false,
        );
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<ColorMaterial>>()
            .init_resource::<HistogramBinCount>()
            .add_observer(open_joint_distribution_view);
        app.insert_resource(graph)
            .insert_resource(InferenceResultResource(results));
        app.world_mut().trigger(OpenJointDistributionView {
            x_node_id: 4,
            y_node_id: 5,
        });
        app.world_mut().flush();
        let (plot, children) = app
            .world_mut()
            .query::<(&JointPlot, &Children)>()
            .single(app.world())
            .unwrap();
        assert_eq!((plot.x_node_id, plot.y_node_id), (5, 4));
        assert_eq!(children.len(), DEFAULT_HISTOGRAM_BINS * 2);
        assert_eq!(plot.data.paths.len(), 3);
        assert_eq!(plot.data.draws, 2);
        let mut names = app.world_mut().query::<&Name>();
        assert_eq!(
            names
                .iter(app.world())
                .filter(|name| name.as_str().starts_with("inferred_class_segment_"))
                .count(),
            DEFAULT_HISTOGRAM_BINS * 2
        );
        let mut named_nodes = app.world_mut().query::<(&Name, &Node)>();
        let top = named_nodes
            .iter(app.world())
            .find(|(name, _)| name.as_str() == "joint_x_marginal")
            .unwrap()
            .1;
        assert_eq!(top.height, px(55.));
        assert_eq!(top.min_height, px(55.));
        assert_eq!(top.flex_shrink, 0.);
        let body = named_nodes
            .iter(app.world())
            .find(|(name, _)| name.as_str() == "joint_heatmap_body")
            .unwrap()
            .1;
        assert_eq!(body.min_height, px(222.));
        assert_eq!(body.flex_shrink, 0.);
    }

    #[test]
    fn full_class_band_uses_cached_rows_while_partial_regions_keep_exact_draw_matches() {
        use bevy::ecs::system::RunSystemOnce;
        let (graph, results) = fixture(
            vec![-2., 0., 2.],
            vec![vec![0., 1., 1.], vec![1., 1., 0.]],
            false,
        );
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<ColorMaterial>>()
            .init_resource::<HistogramBinCount>()
            .init_resource::<SampleSelections>()
            .add_observer(open_joint_distribution_view);
        app.insert_resource(graph)
            .insert_resource(InferenceResultResource(results));
        app.world_mut().trigger(OpenJointDistributionView {
            x_node_id: 5,
            y_node_id: 4,
        });
        app.world_mut().flush();
        app.world_mut()
            .run_system_once(
                |mut commands: Commands,
                 plots: Query<&JointPlot>,
                 mut selections: ResMut<SampleSelections>| {
                    select_joint_polygon(
                        &mut commands,
                        plots.single().unwrap(),
                        vec![
                            Vec2::new(-0.1, -0.1),
                            Vec2::new(1.1, -0.1),
                            Vec2::new(1.1, 0.45),
                            Vec2::new(-0.1, 0.45),
                        ],
                        &mut selections,
                    );
                },
            )
            .unwrap();
        let selected = app.world().resource::<SampleSelections>();
        assert!(matches!(
            selected.entries[0].source,
            SelectionSource::Category { class: 1, .. }
        ));
        assert!(selected.entries[0].draws_by_instance.is_empty());
        assert_eq!(selected.point_count(), 4);
        assert!(!app.world().contains_resource::<JointSelectionJobs>());
        app.world_mut().trigger(OpenJointDistributionView {
            x_node_id: 5,
            y_node_id: 4,
        });
        app.world_mut().flush();
        let summary = app
            .world()
            .resource::<super::super::selection_stats::SelectionSummary>();
        assert_eq!(summary.moments[0].1.count, 1.);
        assert_eq!(summary.moments[0].1.mean, 0.);
        assert_eq!(summary.moments[1].1.mean, 1.);
        assert_eq!(summary.total_count, 3.);
        let mut overlays = app.world_mut().query::<(&Name, &Node)>();
        assert_eq!(
            overlays
                .iter(app.world())
                .filter(|(name, _)| name.as_str() == "joint_marginal_selection")
                .count(),
            DEFAULT_HISTOGRAM_BINS + 2
        );
        assert!(
            overlays
                .iter(app.world())
                .any(|(name, node)| name.as_str() == "joint_marginal_selection"
                    && node.height == percent(100.)
                    && node.border.top == px(2.))
        );
        app.world_mut()
            .run_system_once(
                |mut commands: Commands,
                 plots: Query<&JointPlot>,
                 mut selections: ResMut<SampleSelections>| {
                    select_joint_polygon(
                        &mut commands,
                        plots.single().unwrap(),
                        vec![
                            Vec2::new(-0.1, -0.1),
                            Vec2::new(0.2, -0.1),
                            Vec2::new(0.2, 0.45),
                            Vec2::new(-0.1, 0.45),
                        ],
                        &mut selections,
                    );
                },
            )
            .unwrap();
        let selected = &app.world().resource::<SampleSelections>().entries[1];
        assert!(matches!(selected.source, SelectionSource::Joint { .. }));
        assert_eq!(
            selected.draws_by_instance,
            HashMap::from([(vec![0], HashSet::from([1]))])
        );
    }

    #[test]
    fn large_joint_lasso_runs_in_background_and_preserves_all_sample_identities() {
        use bevy::ecs::system::RunSystemOnce;
        let (graph, mut results) = fixture(
            (0..200).map(|row| row as f64).collect(),
            vec![(0..200).map(|row| (row % 2) as f64).collect()],
            false,
        );
        let row = results.samples_by_node[&4][0].clone();
        let global = results.samples_by_node[&6][0].clone();
        results.samples_by_node.insert(4, vec![row; 1_000]);
        results.samples_by_node.insert(6, vec![global; 1_000]);
        results.n_samples = 1_000;
        let data = JointData::new(&graph, &results, 5, 4).unwrap();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SampleSelections>()
            .add_systems(Update, poll_joint_selections);
        app.insert_resource(InferenceResultResource(results));
        app.world_mut().spawn(JointPlot {
            x_node_id: 5,
            y_node_id: 4,
            x_domain: HistogramDomain { min: 0., max: 199. },
            y_domain: HistogramDomain {
                min: -0.5,
                max: 1.5,
            },
            data,
            category_counts: None,
        });
        app.world_mut()
            .run_system_once(
                |mut commands: Commands,
                 plots: Query<&JointPlot>,
                 mut selections: ResMut<SampleSelections>| {
                    select_joint_polygon(
                        &mut commands,
                        plots.single().unwrap(),
                        vec![
                            Vec2::splat(-0.1),
                            Vec2::new(1.1, -0.1),
                            Vec2::splat(1.1),
                            Vec2::new(-0.1, 1.1),
                        ],
                        &mut selections,
                    );
                },
            )
            .unwrap();
        assert!(
            app.world()
                .resource::<SampleSelections>()
                .entries
                .is_empty()
        );
        assert!(app.world().resource::<JointSelectionJobs>().is_pending());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !app.world().resource::<JointSelectionJobs>().0.is_empty() {
            app.update();
            assert!(std::time::Instant::now() < deadline);
            std::thread::yield_now();
        }
        let selected = &app.world().resource::<SampleSelections>().entries[0];
        assert_eq!(selected.point_count(), 200_000);
        assert_eq!(selected.draws_by_instance[&vec![199]].len(), 1_000);
    }
}
