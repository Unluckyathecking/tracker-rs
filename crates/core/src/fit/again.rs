//! The same curve once its points have moved a little.

use super::equations::Meeting;
use super::solve::refine;
use super::{Datum, Model, Together, from_first, origin, reference, telling};
use crate::geom::Measured;
use nalgebra::DVector;

/// A curve that was found, as the solver knows it.
pub(crate) struct Curve {
    pub model: Model,
    /// Where the fit's `t` counts from, and where the solver's does.
    pub start: f64,
    pub first: f64,
    pub best: DVector<f64>,
}

impl Curve {
    /// The parameters of the curve through the same points in slightly other places, in
    /// the order of [`Model::parameters`].
    ///
    /// The best curve has then moved a little too, so look for it from here. To search for
    /// a period afresh takes the square of the number of points.
    pub fn moved_to(&self, runs: &[Vec<Datum>]) -> Option<Vec<f64>> {
        let all = from_first(runs, self.first);
        // Links between errors change how certain the curve is, but not where it goes.
        let together = vec![Together::default(); all.len()];
        let (runs, _) = telling(&all, reference(&all), &together);
        let best = refine(self.model, &runs, self.best.clone());
        let chi2 = Meeting::new(self.model, &runs, &best).chi2();
        let (best, _) = origin::moved(self.model, &best, self.first - self.start);
        let mut parameters: Vec<Measured> = best
            .iter()
            .map(|value| Measured::new(*value, 0.0))
            .collect();
        (self.model.shape().forms.to_shown)(&mut parameters);
        let values: Vec<f64> = parameters.iter().map(|m| m.value).collect();
        (chi2.is_finite() && values.iter().all(|value| value.is_finite())).then_some(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fit::fit_runs_from;
    use crate::synth::Noise;
    use std::f64::consts::TAU;

    /// The solver's parameters for each, the last two for less than one swing.
    const CURVES: [(Model, &[f64]); 7] = [
        (Model::Line, &[0.2, 0.4]),
        (Model::Parabola, &[0.2, 1.0, -1.6]),
        (Model::Exponential, &[0.5, -0.4, 1.5]),
        (Model::Sine, &[0.1, 0.3, 1.0, 9.0]),
        (Model::DampedSine, &[0.1, 0.3, 1.0, 9.0, 0.4]),
        (Model::Sine, &[0.1, 0.3, 1.0, 0.9 * TAU / 2.0]),
        (Model::Sine, &[0.1, 0.3, 0.0, 0.55 * TAU / 2.0]),
    ];

    /// As a lens would move them: further out by more.
    fn moved(value: f64, by: f64) -> f64 {
        value * (1.0 + by * (1.0 + value * value))
    }

    #[test]
    fn it_finds_what_a_fresh_search_does() {
        let mut rng = Noise::new(12);
        let samples = Model::ALL.map(|model| {
            let mut truth = model.sample().parameters.to_vec();
            (model.shape().forms.to_solver)(&mut truth);
            (model, truth)
        });
        let samples = samples.iter().map(|(model, truth)| (*model, &truth[..]));
        for (model, truth) in CURVES.into_iter().chain(samples) {
            let mut runs = vec![Vec::new(), Vec::new()];
            for k in 0..60 {
                let time = f64::from(k) / 30.0;
                let value = model.inner(truth, time) + 0.002 * rng.gaussian();
                runs[usize::from(k > 39)].push(Datum {
                    time: 5.0 + time,
                    value,
                    sigma: 0.002,
                });
            }
            let find = |runs: &[Vec<Datum>]| {
                fit_runs_from(model, runs, 4.0, None, &vec![Together::default(); 2]).unwrap()
            };
            let (_, curve) = find(&runs);
            for by in [-0.01, 0.01] {
                let mut runs = runs.clone();
                for d in runs.iter_mut().flatten() {
                    d.value = moved(d.value, by);
                }
                let near = curve.moved_to(&runs).unwrap();
                for (near, fresh) in near.iter().zip(find(&runs).0.parameters) {
                    let apart = (near - fresh.value).abs() / fresh.sigma;
                    assert!(apart < 1e-3, "{model:?} {truth:?}: {near} {fresh:?}");
                }
            }
        }
    }
}
