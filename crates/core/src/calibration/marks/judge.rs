//! Decide what marks along a ruler can settle.

use super::correction::{Correction, parts};
use super::fit::{BULGE, Numbers, TILT, fit, misses};
use crate::calibration::{CLICK_SIGMA, CalibrationError, Lens};
use crate::geom::{Point, small_sample_widening};

/// With fewer, one bad click cannot be told from a bent picture.
pub const FEWEST: usize = 5;
/// From this many, the marks show how good the clicks were. Fewer can look better than they
/// are by luck: with five or six clicks of the usual error, intervals then held the truth as
/// little as 87 % of the time.
const ENOUGH: usize = 7;
/// The largest gap in the picture over the smallest. A missed mark doubles one.
const UNEVEN: f64 = 1.5;
/// Error of the scale anywhere along the ruler that leaves the two ends the better
/// choice.
const VAGUE: f64 = 0.04;
/// Normal scores that chance passes 1 time in 200, and 1 in 100.
const ONE_IN_200: f64 = 2.576;
const ONE_IN_100: f64 = 2.326;

/// What the marks came to.
pub enum Judged {
    /// Only the two ends are used.
    Ends {
        more: usize,
        uneven: Option<f64>,
    },
    Corrected(Box<Correction>),
}

/// Whether the first and last marks have the others between them, in order and at
/// about even steps.
fn are_even(marks: &[Point]) -> bool {
    let whole = marks[marks.len() - 1] - marks[0];
    let gap = |pair: &[Point]| {
        let gap = pair[1] - pair[0];
        (gap.x * whole.x + gap.y * whole.y) / whole.length()
    };
    let gaps = || marks.windows(2).map(gap);
    let smallest = gaps().fold(f64::INFINITY, f64::min);
    smallest > 0.0 && gaps().fold(0.0, f64::max) <= UNEVEN * smallest
}

/// A sum of squares of that many standard errors as a normal score (Wilson and
/// Hilferty 1931).
fn score(squares: f64, freedom: usize) -> f64 {
    let part = 2.0 / (9.0 * freedom as f64);
    ((squares / freedom as f64).cbrt() - (1.0 - part)) / part.sqrt()
}

/// How far the marks lie from where they should, along the ruler and across it.
fn misfit(lens: Lens, marks: &[Point], numbers: &Numbers) -> (f64, f64) {
    let whole = marks[marks.len() - 1] - marks[0];
    let e = whole * (1.0 / whole.length());
    let add = |(along, across): (f64, f64), m: Point| {
        let (a, c) = (m.x * e.x + m.y * e.y, m.x * e.y - m.y * e.x);
        (along + a * a, across + c * c)
    };
    misses(lens, marks, numbers)
        .into_iter()
        .fold((0.0, 0.0), add)
}

pub fn judge(lens: Lens, marks: &[Point]) -> Result<Judged, CalibrationError> {
    let ends = |more, uneven| Ok(Judged::Ends { more, uneven });
    if !are_even(marks) {
        return Err(CalibrationError::UnevenMarks);
    }
    let count = marks.len();
    if count < FEWEST {
        return ends(FEWEST - count, None);
    }
    let found = fit(lens, marks, 6);
    if !found.is_settled {
        return ends(0, None);
    }
    let (along, across) = misfit(lens, marks, &found.numbers);
    let best = CLICK_SIGMA / lens.click_error();
    let least = if count < ENOUGH { 1.0 } else { best };
    let rough = roughness(count, along, across, least).ok_or(CalibrationError::StrayMark)?;
    for (which, most) in [(BULGE, 0.75), (TILT, 0.55)] {
        let bend = found.numbers[which].abs();
        if bend > most {
            // Marks close together can seem to bend by any amount, which is nobody's
            // mistake.
            let is_chance = bend < 3.0 * rough * found.root.row(which).norm();
            return if is_chance {
                ends(0, None)
            } else {
                Err(CalibrationError::StrayMark)
            };
        }
    }
    let flat = misfit(lens, marks, &fit(lens, marks, 4).numbers).0;
    let is_uneven = score((flat - along).max(0.0) / rough.powi(2), 2) > ONE_IN_100;
    let uneven = is_uneven.then(|| unevenness(lens, &found.numbers));
    let correction = Correction::new(lens, &found, rough, uneven);
    if correction.marks_error(lens) > VAGUE {
        return ends(0, uneven);
    }
    Ok(Judged::Corrected(Box::new(correction)))
}

/// By how much the scale differs along the ruler, as a share.
fn unevenness(lens: Lens, numbers: &Numbers) -> f64 {
    let sizes = parts(lens, numbers).map(|[p, q]| p.distance(q));
    let least = sizes.into_iter().fold(f64::INFINITY, f64::min);
    sizes.into_iter().fold(0.0, f64::max) / least - 1.0
}

/// How many times the usual error the clicks seem to have, allowing for how few there
/// are to judge by, but no less than `least`. `None` if that is more than rough clicking.
fn roughness(count: usize, along: f64, across: f64, least: f64) -> Option<f64> {
    // Each way, two of the numbers fit the marks. The bulge and tilt show along them.
    let (free_along, free_across) = (count - 4, count - 2);
    let level = |squares: f64, freedom: usize| (squares / freedom as f64).sqrt();
    let most = if count < 8 { 2.0 } else { 3.0 };
    let is_chance = score(along, free_along).max(score(across, free_across)) < ONE_IN_200;
    if !is_chance && level(along, free_along).max(level(across, free_across)) > most {
        return None;
    }
    let free = free_along + free_across;
    // A slip along the ruler must not hide among good clicks across it.
    let slip = level(along, free_along) * small_sample_widening(free_along).min(1.5);
    let all = level(along + across, free) * small_sample_widening(free);
    Some(slip.max(all).max(least))
}
