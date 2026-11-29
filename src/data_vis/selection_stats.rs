//! Exact incremental moments for the selection summary in the global sidebar.
use super::*;

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct SelectionMoments {
    pub count: f64,
    pub mean: f64,
    pub m2: f64,
    pub min: f64,
    pub max: f64,
}
impl SelectionMoments {
    pub fn add(&mut self, value: f64, weight: f64) {
        if weight <= 0. {
            return;
        }
        if self.count == 0. {
            self.min = value;
            self.max = value;
        }
        self.min = self.min.min(value);
        self.max = self.max.max(value);
        let count = self.count + weight;
        let delta = value - self.mean;
        self.mean += delta * weight / count;
        self.m2 += weight * delta * (value - self.mean);
        self.count = count;
    }
    pub fn merge(&mut self, other: Self) {
        if other.count == 0. {
            return;
        }
        if self.count == 0. {
            *self = other;
            return;
        }
        let count = self.count + other.count;
        let delta = other.mean - self.mean;
        self.m2 += other.m2 + delta * delta * self.count * other.count / count;
        self.mean += delta * other.count / count;
        self.count = count;
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
    }
    pub fn sd(&self) -> f64 {
        if self.count > 1. {
            (self.m2.max(0.) / (self.count - 1.)).sqrt()
        } else {
            0.
        }
    }
    pub(super) fn from_samples(samples: &[WeightedSample]) -> Self {
        let mut stats = Self::default();
        for sample in samples {
            stats.add(sample.value, sample.weight);
        }
        stats
    }
}
#[derive(Resource, Default)]
pub(crate) struct SelectionSummary(pub Vec<(String, SelectionMoments)>);
#[derive(Component)]
pub struct SelectionSummaryText;

pub(super) fn publish(commands: &mut Commands, label: &str, samples: Option<&[WeightedSample]>) {
    commands.insert_resource(SelectionSummary(
        samples
            .map(|s| vec![(label.to_string(), SelectionMoments::from_samples(s))])
            .unwrap_or_default(),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn merged_selection_moments_match_histogram_statistics() {
        let samples = [
            WeightedSample {
                value: -3.,
                weight: 2.,
            },
            WeightedSample {
                value: 1.,
                weight: 1.,
            },
            WeightedSample {
                value: 7.,
                weight: 3.,
            },
        ];
        let mut stats = SelectionMoments::from_samples(&samples[..1]);
        stats.merge(SelectionMoments::from_samples(&samples[1..]));
        assert_eq!(stats.count, 6.);
        assert!((stats.mean - weighted_mean(&samples)).abs() < 1e-12);
        assert!((stats.sd() - weighted_standard_deviation(&samples)).abs() < 1e-12);
        assert_eq!((stats.min, stats.max), (-3., 7.));
    }
}

#[cfg(test)]
mod sidebar_tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    #[test]
    fn selection_sidebar_displays_statistics_and_the_matching_count() {
        let mut app = App::new();
        app.insert_resource(SampleSelections {
            entries: vec![SampleSelection {
                source: SelectionSource::Histogram {
                    node_id: 1,
                    lower: 0.,
                    upper: 10.,
                },
                context_plate_ids: vec![],
                context_instance_paths: vec![vec![]],
                draws_by_instance: HashMap::new(),
            }],
        });
        let mut moments = SelectionMoments::default();
        for value in [1., 2., 3.] {
            moments.add(value, 1.);
        }
        app.insert_resource(SelectionSummary(vec![("x".into(), moments)]));
        app.world_mut()
            .spawn((HistogramSelectionControls, Node::default()));
        let status = app
            .world_mut()
            .spawn((HistogramSelectionStatus, Text::new("")))
            .id();
        let text = app
            .world_mut()
            .spawn((SelectionSummaryText, Text::new("")))
            .id();
        app.world_mut()
            .run_system_once(update_histogram_selection_controls)
            .unwrap();
        assert_eq!(
            app.world().get::<Text>(status).unwrap().0,
            "3 samples selected"
        );
        let text = &app.world().get::<Text>(text).unwrap().0;
        assert!(text.contains("Mean: 2.0000"));
        assert!(text.contains("SD: 1.0000"));
        assert!(text.contains("Min: 1.0000"));
        assert!(text.contains("Max: 3.0000"));
    }
}
