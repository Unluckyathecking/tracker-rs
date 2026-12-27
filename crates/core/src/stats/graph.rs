//! Gradient of a graph and the area under it.

mod speed;

use super::{Answer, Note, Reading, StatsError, all_present, weighted};
use crate::kinematics::MAX_WINDOW;
use nalgebra::{Matrix3, Vector3};
use std::collections::{BTreeMap, BTreeSet};

/// Check a graph's points, and bring the times asked about to lie among them.
fn check(times: &[f64], readings: &[Reading], asked: [f64; 2]) -> Result<[f64; 2], StatsError> {
    const FEWEST: usize = 3;
    // Half of the last digit in the message below, and a little for rounding, so
    // that the ends can be typed as they are shown.
    const SHOWN: f64 = 0.000_500_001;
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
    if asked
        .iter()
        .all(|t| (from - SHOWN..=to + SHOWN).contains(t))
    {
        Ok(asked.map(|t| t.clamp(from, to)))
    } else {
        Err(StatsError::Outside { from, to })
    }
}

/// Longest interval that still counts as ordinary for these times. One missing
/// frame is let through. Of two middle steps the shorter is taken as typical, or
/// a gap between three points would pass for one.
fn longest_step(times: &[f64]) -> f64 {
    let mut steps: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).collect();
    steps.sort_by(f64::total_cmp);
    2.5 * steps[(steps.len() - 1) / 2]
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
/// [`crate::kinematics`]. As there, a window can be at most [`MAX_WINDOW`] points.
///
/// The uncertainty also comes from there, so that a graph of places has the same as their
/// speed: it allows for errors that go together in neighbouring points and for bends that
/// the window can't follow, as far as the points show them.
pub fn gradient(
    times: &[f64],
    readings: &[Reading],
    at: f64,
    window: usize,
) -> Result<Answer, StatsError> {
    let [at, _] = check(times, readings, [at, at])?;
    if let Some((times, readings)) = part_at(times, readings, at) {
        let at = at.clamp(times[0], times[times.len() - 1]);
        return gradient(&times, &readings, at, window);
    }
    let count = window.clamp(3, MAX_WINDOW).min(times.len());
    let (lo, hi) = nearest(times, at, count);
    // Near a gap all the points used can lie on one side of `at`.
    let unstated = readings.iter().all(|r| r.sigma() == 0.0);
    let note =
        gap(times, times[lo].min(at), times[hi - 1].max(at)).or(unstated.then_some(Note::Unstated));
    if let Some(reading) = speed::of_followed(times, readings, at, window) {
        return Ok(Answer { reading, note });
    }
    let more = speed::of_separate(times, readings, at, window);
    let weights = &weights(&own_sigmas(readings))[lo..hi];
    let shared = shared(readings);
    let (times, readings) = (&times[lo..hi], &readings[lo..hi]);
    let unit = times.iter().map(|t| (t - at).abs()).fold(0.0, f64::max);
    let row = |t: f64| {
        let u = (t - at) / unit;
        Vector3::new(1.0, u, u * u)
    };
    let mut normal = Matrix3::zeros();
    for (t, w) in times.iter().zip(weights) {
        normal += row(*t) * row(*t).transpose() * *w;
    }
    let inverse = normal.try_inverse().ok_or(StatsError::TooFewPoints(3))?;
    // The fitted slope is a weighted sum of the readings.
    let slope = inverse.column(1) / unit;
    let parts: Vec<(f64, &Reading)> = times
        .iter()
        .zip(weights)
        .zip(readings)
        .map(|((t, w), reading)| (slope.dot(&row(*t)) * w, reading))
        .collect();
    let given = weighted(&parts);
    // The points show how good they are, but nothing of what all of them share, such as the
    // scale. That stays as it is.
    let (whole, own) = given.split(&shared);
    let square = |((share, _), w): (&(f64, &Reading), &f64)| share * share / w;
    let alone = parts.iter().zip(weights).map(square).sum::<f64>().sqrt();
    let wider = more.map_or(1.0, |more| more.over(own.sigma(), alone));
    Ok(Answer {
        reading: weighted(&[(1.0, &whole), (wider, &own)]).at(given.value),
        note,
    })
}

/// The points of the part of the motion that a time is in, or nearest to. None if there is only
/// one part.
fn part_at(times: &[f64], readings: &[Reading], at: f64) -> Option<(Vec<f64>, Vec<Reading>)> {
    if readings.windows(2).all(|two| two[0].part == two[1].part) {
        return None;
    }
    let (nearest, _) = nearest(times, at, 1);
    let points = times.iter().zip(readings);
    let alike = points.filter(|(_, reading)| reading.part == readings[nearest].part);
    Some(
        alike
            .map(|(time, reading)| (*time, reading.clone()))
            .unzip(),
    )
}

/// The sources of error that move all readings, such as the scale. The one reading that
/// distances are measured from can do without.
fn shared(readings: &[Reading]) -> BTreeSet<usize> {
    let mut uses: BTreeMap<usize, usize> = BTreeMap::new();
    for (source, _) in readings.iter().flat_map(|r| &r.errors) {
        *uses.entry(*source).or_default() += 1;
    }
    uses.retain(|_, count| *count + 1 >= readings.len());
    uses.into_keys().collect()
}

/// The uncertainty of each reading without what moves all of them. That says nothing about
/// which one is better than another.
fn own_sigmas(readings: &[Reading]) -> Vec<f64> {
    let shared = shared(readings);
    let own = |r: &Reading| {
        let errors = r
            .errors
            .iter()
            .filter(|(s, _)| r.run.is_none() && !shared.contains(s));
        let errors = errors.map(|(_, e)| e * e);
        let together = r.together.iter().map(|(_, e)| e * e);
        errors.chain(together).sum::<f64>().sqrt()
    };
    let sigmas: Vec<f64> = readings.iter().map(own).collect();
    if sigmas.iter().all(|s| *s == 0.0) {
        return readings.iter().map(Reading::sigma).collect();
    }
    sigmas
}

/// How much each reading counts, by its own uncertainty.
fn weights(sigmas: &[f64]) -> Vec<f64> {
    let mut sorted = sigmas.to_vec();
    sorted.sort_by(f64::total_cmp);
    let typical = sorted[sorted.len() / 2];
    if !(typical > 0.0 && typical.is_finite()) {
        return vec![1.0; sigmas.len()];
    }
    let weight = |s: &f64| match s / typical {
        // No error at all, but for rounding, as at the first point when distances
        // are measured from it. It is no better a point than the others.
        r if r < 1e-9 => 1.0,
        // One point claiming near perfection must not outweigh the rest.
        r => r.max(0.01).powi(-2),
    };
    sigmas.iter().map(weight).collect()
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
/// lines always miss the same way on a bend. Gaps are crossed in a straight line, and so is
/// the step from one part of a motion to the next.
pub fn area(times: &[f64], readings: &[Reading], from: f64, to: f64) -> Result<Answer, StatsError> {
    let [from, to] = check(times, readings, [from, to])?;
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
        if step <= longest && readings[i].part == readings[i + 1].part {
            let same = |m: usize| readings[m - 1].part == readings[m + 1].part;
            add_bend(&mut shares, times, i, bend * step.powi(3) / 2.0, same);
        }
    }
    let parts: Vec<(f64, &Reading)> = shares.into_iter().zip(readings).collect();
    Ok(Answer {
        reading: weighted(&parts),
        note: gap(times, from, to),
    })
}

/// Add `amount` times the second derivative over step `i`, averaged over the
/// parabolas through that step and the point before or after it, if `is_one` says that these
/// can have one about their middle point.
fn add_bend(
    shares: &mut [f64],
    times: &[f64],
    i: usize,
    amount: f64,
    is_one: impl Fn(usize) -> bool,
) {
    let middles: Vec<usize> = [i, i + 1]
        .into_iter()
        .filter(|m| *m > 0 && m + 1 < times.len() && is_one(*m))
        .collect();
    for m in &middles {
        let (before, after) = (times[*m] - times[m - 1], times[m + 1] - times[*m]);
        let each = 2.0 * amount / middles.len() as f64;
        shares[m - 1] += each / (before * (before + after));
        shares[*m] -= each / (before * after);
        shares[m + 1] += each / (after * (before + after));
    }
}
