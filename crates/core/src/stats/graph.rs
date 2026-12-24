//! Gradient of a graph and the area under it.

use super::{Answer, Note, Reading, StatsError, all_present, weighted};
use nalgebra::{Matrix3, Vector3};

/// Check a graph's points, and that the times asked about lie among them.
fn check(times: &[f64], readings: &[Reading], asked: [f64; 2]) -> Result<(), StatsError> {
    const FEWEST: usize = 3;
    all_present(readings)?;
    if times.len() != readings.len()
        || times.iter().any(|t| !t.is_finite())
        || times.windows(2).any(|w| w[0] >= w[1])
    {
        return Err(StatsError::TimesOutOfOrder);
    }
    if times.len() < FEWEST {
        return Err(StatsError::TooFewPoints(FEWEST));
    }
    let (from, to) = (times[0], times[times.len() - 1]);
    if asked.iter().all(|t| (from..=to).contains(t)) {
        Ok(())
    } else {
        Err(StatsError::Outside { from, to })
    }
}

/// Longest interval that still counts as ordinary for these times. One missing
/// frame is let through.
fn longest_step(times: &[f64]) -> f64 {
    let mut steps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
    steps.sort_by(f64::total_cmp);
    2.5 * steps[steps.len() / 2]
}

/// The widest gap that overlaps `from` to `to`.
fn gap(times: &[f64], from: f64, to: f64) -> Option<Note> {
    let longest = longest_step(times);
    times
        .windows(2)
        .filter(|w| w[1] - w[0] > longest && w[1] > from && w[0] < to)
        .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
        .map(|w| Note::Gap {
            from: w[0],
            to: w[1],
        })
}

/// Gradient of a graph at any time from its first point to its last: the slope
/// there of a parabola through the nearest `window` points, as for speeds in
/// [`crate::kinematics`]. As there, the uncertainty does not cover a window too
/// wide for the motion.
pub fn gradient(
    times: &[f64],
    readings: &[Reading],
    at: f64,
    window: usize,
) -> Result<Answer, StatsError> {
    check(times, readings, [at, at])?;
    let (lo, hi) = nearest(times, at, window.clamp(3, times.len()));
    let (times, readings) = (&times[lo..hi], &readings[lo..hi]);
    let unit = times.iter().map(|t| (t - at).abs()).fold(0.0, f64::max);
    let row = |t: f64| {
        let u = (t - at) / unit;
        Vector3::new(1.0, u, u * u)
    };
    let weights = weights(readings);
    let mut normal = Matrix3::zeros();
    for (t, w) in times.iter().zip(&weights) {
        normal += row(*t) * row(*t).transpose() * *w;
    }
    let inverse = normal.try_inverse().ok_or(StatsError::TooFewPoints(3))?;
    // The fitted slope is a weighted sum of the readings.
    let slope = inverse.column(1) / unit;
    let parts: Vec<(f64, &Reading)> = times
        .iter()
        .zip(&weights)
        .zip(readings)
        .map(|((t, w), reading)| (slope.dot(&row(*t)) * w, reading))
        .collect();
    Ok(Answer {
        reading: weighted(&parts),
        note: gap(times, times[0], times[times.len() - 1]),
    })
}

/// How much each reading counts, by its uncertainty.
fn weights(readings: &[Reading]) -> Vec<f64> {
    let sigmas: Vec<f64> = readings.iter().map(Reading::sigma).collect();
    let mut sorted = sigmas.clone();
    sorted.sort_by(f64::total_cmp);
    let typical = sorted[sorted.len() / 2];
    if !(typical > 0.0 && typical.is_finite()) {
        return vec![1.0; readings.len()];
    }
    // One point claiming perfection must not outweigh the rest.
    let relative = |s: &f64| (s / typical).max(0.01);
    sigmas.iter().map(|s| relative(s).powi(-2)).collect()
}

/// The range of `count` points closest in time.
fn nearest(times: &[f64], at: f64, count: usize) -> (usize, usize) {
    let mut lo = times.partition_point(|t| *t < at);
    let mut hi = lo;
    while hi - lo < count {
        if hi == times.len() || (lo > 0 && at - times[lo - 1] <= times[hi] - at) {
            lo -= 1;
        } else {
            hi += 1;
        }
    }
    (lo, hi)
}

/// Area between a graph and the time axis from one time to another, counted as
/// negative below the axis.
///
/// The points are joined by parabolas through their neighbours, since straight
/// lines always miss the same way on a bend. Gaps are crossed in a straight line.
pub fn area(times: &[f64], readings: &[Reading], from: f64, to: f64) -> Result<Answer, StatsError> {
    check(times, readings, [from, to])?;
    let (from, to) = (from.min(to), from.max(to));
    let longest = longest_step(times);
    let mut shares = vec![0.0; times.len()];
    for i in 0..times.len() - 1 {
        let step = times[i + 1] - times[i];
        let part = |t: f64| ((t - times[i]) / step).clamp(0.0, 1.0);
        let (a, b) = (part(from), part(to));
        // Integrals of z and of z^2 - z over the part of the step in use.
        let first = (b * b - a * a) / 2.0;
        let bend = (b.powi(3) - a.powi(3)) / 3.0 - first;
        shares[i] += step * (b - a - first);
        shares[i + 1] += step * first;
        if step <= longest {
            add_bend(&mut shares, times, i, bend * step.powi(3) / 2.0);
        }
    }
    let parts: Vec<(f64, &Reading)> = shares.into_iter().zip(readings).collect();
    Ok(Answer {
        reading: weighted(&parts),
        note: gap(times, from, to),
    })
}

/// Add `amount` times the second derivative over step `i`, averaged over the
/// parabolas through that step and the point before or after it.
fn add_bend(shares: &mut [f64], times: &[f64], i: usize, amount: f64) {
    let middles: Vec<usize> = [i, i + 1]
        .into_iter()
        .filter(|m| *m > 0 && m + 1 < times.len())
        .collect();
    for m in &middles {
        let (before, after) = (times[*m] - times[m - 1], times[m + 1] - times[*m]);
        let each = 2.0 * amount / middles.len() as f64;
        shares[m - 1] += each / (before * (before + after));
        shares[*m] -= each / (before * after);
        shares[m + 1] += each / (after * (before + after));
    }
}
