//! Whether values scatter about a steady one, or change with time.

use tracker_core::analysis::Analysis;
use tracker_core::fit::{Doubt, Model};
use tracker_core::project::FitChoice;
use tracker_core::stats::{Reading, Summary, change};

/// How the values of a part follow one another. Each allows less than the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// Nothing links them, so they have a standard error.
    Separate,
    /// They are known to share errors with their neighbours. The uncertainty of the mean
    /// allows for that.
    Linked,
    /// They were taken for separate, but follow one another too closely for that. So the
    /// uncertainty of the mean may be too small as well.
    SeenLinked,
    /// They change with time by more than errors can explain.
    Changes,
}

/// `drift` is how far a straight line through them says that they moved, if that is sure.
pub fn pattern(readings: &[Reading], summary: &Summary, drift: Option<f64>) -> Pattern {
    let spread = summary.deviation.as_ref().map_or(0.0, |d| d.value);
    // Points spaced evenly along a line spread by its rise over the square root of 12. A
    // drift that is sure but makes up little of the spread takes nothing from it.
    let is_drift = drift.is_some_and(|drift| drift.abs() / 12f64.sqrt() > 0.5 * spread);
    if is_drift || moves_beyond_errors(readings, summary) {
        Pattern::Changes
    } else if summary.standard_error.is_none() {
        Pattern::Linked
    } else if follow_closely(readings) {
        Pattern::SeenLinked
    } else {
        Pattern::Separate
    }
}

/// Whether the largest and the smallest are further apart than errors put them, with the
/// others in some order between. One point far off is not a change.
fn moves_beyond_errors(readings: &[Reading], summary: &Summary) -> bool {
    /// Among 60 errors that are separate, the two furthest apart differ by about 3.3 times
    /// the uncertainty of their difference.
    const FAR: f64 = 4.0;
    let range = change(&summary.minimum, &summary.maximum).measured();
    let is_far = range.value > FAR * range.sigma;
    let in_order = steps(readings).is_some_and(|steps| steps < 1.0);
    is_far && (in_order || only_goes_one_way(readings))
}

/// With three points or four, steps say too little.
fn only_goes_one_way(readings: &[Reading]) -> bool {
    let goes = |way: fn(f64) -> bool| readings.windows(2).all(|w| way(w[1].value - w[0].value));
    goes(|step| step > 0.0) || goes(|step| step < 0.0)
}

/// The mean square of the steps from each value to the next, over that of how far the values
/// lie from their mean: about 2 for separate values and near 0 for a smooth curve (von
/// Neumann, 1941). None if they are all the same.
fn steps(readings: &[Reading]) -> Option<f64> {
    // Measured from one of the values, large numbers keep their last digits.
    let base = readings.first()?.value;
    let values: Vec<f64> = readings.iter().map(|r| r.value - base).collect();
    let mean = values.iter().sum::<f64>() / values.len() as f64;
    let away: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
    let steps: f64 = values.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
    (away > 0.0).then(|| steps / away)
}

/// Whether separate errors would hardly ever, about once in 150 times, have such small steps.
fn follow_closely(readings: &[Reading]) -> bool {
    const UNLIKELY: f64 = 2.5;
    let n = readings.len() as f64;
    let usual = 2.0 * ((n - 2.0) / (n * n - 1.0)).sqrt();
    n > 2.0 && steps(readings).is_some_and(|steps| 2.0 - steps > UNLIKELY * usual)
}

/// How far the places drift along a straight line, or a velocity along the parabola that
/// belongs to it, if it is sure that they do. `seconds` is how long the part takes.
///
/// It finds a slow drift that is hidden among the errors of single points, and allows for the
/// link between them.
pub fn drift(analysis: &Analysis, choice: FitChoice, seconds: f64) -> Option<f64> {
    const SURE: f64 = 3.0;
    let slope = match choice.model {
        Model::Line => 1,
        Model::Parabola => 2,
        _ => return None,
    };
    let fit = analysis.fit(choice).ok()?;
    let slope = fit.parameters.get(slope)?;
    // Then its uncertainty means nothing.
    let is_known = !fit.doubts.contains(&Doubt::Misses);
    let is_sure = slope.value.abs() > SURE * slope.sigma;
    (is_known && is_sure).then_some(slope.value * seconds)
}

#[cfg(test)]
mod tests;
