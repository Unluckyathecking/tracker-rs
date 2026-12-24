//! The search for the best curve.

use super::equations::Meeting;
use super::{Datum, FitError, Model, guess};
use nalgebra::DVector;

/// The best curve. Steps between runs can hide the shape from the first guess, so
/// with several runs try a guess from the first alone as well.
pub fn solve(model: Model, runs: &[&[Datum]]) -> Result<DVector<f64>, FitError> {
    // Guessing a period needs the points in order of time.
    let mut all = runs.concat();
    all.sort_by(|a, b| a.time.total_cmp(&b.time));
    let enough = runs[0].len() > model.parameters().len();
    let alone = (runs.len() > 1 && enough).then_some(runs[0]);
    [Some(all.as_slice()), alone]
        .into_iter()
        .flatten()
        .filter_map(|data| guess::start(model, data))
        .map(|guess| {
            let best = refine(model, runs, guess);
            let chi2 = Meeting::new(model, runs, &best).chi2();
            (best, chi2)
        })
        // A curve too large to work with is no answer.
        .filter(|(_, chi2)| chi2.is_finite())
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(best, _)| best)
        .ok_or(FitError::Undetermined)
}

/// Levenberg-Marquardt from a good start.
pub fn refine(model: Model, runs: &[&[Datum]], mut p: DVector<f64>) -> DVector<f64> {
    let mut damping = 1e-3;
    let mut here = Meeting::new(model, runs, &p);
    for _ in 0..100 {
        let mut damped = here.normal();
        for k in 0..p.len() {
            damped[(k, k)] *= 1.0 + damping;
        }
        let Some(step) = damped
            .cholesky()
            .map(|c| c.solve(&here.slopes.tr_mul(&here.misses)))
        else {
            return p;
        };
        let next = &p + &step;
        let there = Meeting::new(model, runs, &next);
        let (before, after) = (here.chi2(), there.chi2());
        if after.is_finite() && after <= before {
            let done = before - after <= 1e-12 * before;
            (p, here) = (next, there);
            damping /= 10.0;
            if done {
                break;
            }
        } else {
            damping *= 10.0;
            if damping > 1e12 {
                break;
            }
        }
    }
    p
}
