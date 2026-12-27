//! A straight line through points that are uncertain along both axes.
//!
//! The other curves here take times as exact. With one quantity against another that is
//! wrong: errors along x spread the points out sideways, and a fit that knows nothing of it
//! finds too flat a line. This one is the line nearest to the points in units of both their
//! uncertainties (Deming 1943, York and others 2004), and it doesn't matter which quantity
//! is along which axis.
//!
//! What is assumed: the uncertainties are right relative to one another, along both axes; and
//! the two errors of one point have nothing to do with each other. As in the rest of
//! [`crate::fit`], how large they really are comes from the scatter about the line.

use super::assumed::Assumed;
use super::equations::{Meeting, inverse};
use super::related::Scatter;
use super::{Datum, Together};
use crate::geom::Measured;
use crate::kinematics::FOLLOWED_LINK;
use nalgebra::{DMatrix, DVector, dvector};
use std::f64::consts::PI;
use thiserror::Error;

/// A point for [`straight`]. An uncertainty of zero means that a value is exact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pair {
    /// Neighbours in time are those whose errors may go together.
    pub time: f64,
    pub x: Measured,
    pub y: Measured,
}

/// What moves the values of all points along one axis at once. The scatter about the line
/// doesn't show it. Each is one standard uncertainty.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Common {
    /// The error of the scale, as a fraction of the values. It is the same error along both
    /// axes, so lengths against lengths lose it. The uncertainties of the points have it in
    /// them, and it is taken out of those first.
    pub scale: f64,
    /// Any other fraction of the values. If nobody knows how much of their uncertainty the
    /// points share, [`Common::at_most`] says how much it can be.
    pub part: f64,
    /// An amount that is added to all of them.
    pub shift: f64,
}

/// How the errors of points that follow each other in time belong together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Neighbours {
    /// As for places that were each clicked.
    Separate,
    /// The same, for uncertainties that somebody gave with the points. The line is never
    /// surer than they make it, however near to it the points happen to lie.
    Stated,
    /// As for places that were followed from picture to picture, and for speeds, which share
    /// some of their places.
    Linked,
}

/// `y = intercept + gradient x`.
#[derive(Clone, Debug, PartialEq)]
pub struct Straight {
    pub gradient: Measured,
    /// Where the line meets `x = 0`.
    pub intercept: Measured,
    /// What to know before trusting it.
    pub doubts: Vec<StraightDoubt>,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum StraightDoubt {
    /// The uncertainties mean nothing then, so don't show them.
    #[error(
        "The points lie much further from the line than their ± allows. They may not be on a straight line, so the ± of its numbers is not known."
    )]
    Misses,
    #[error(
        "Neighbouring points lie off the line together, so they may not be on a straight line. The ± may be too small if so."
    )]
    Linked,
    #[error(
        "The points are not spread out far along the bottom axis for how uncertain they are there. The ± of the line is rough."
    )]
    Blurred,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum StraightError {
    #[error("A line of best fit needs at least 3 points.")]
    TooFewPoints,
    #[error("Every point needs two numbers and their uncertainties.")]
    BadPoint,
    #[error(
        "The points are not spread out along the bottom axis, so there is no gradient to find."
    )]
    Upright,
}

impl Common {
    /// The most that points with these values can share, if nobody knows more than their whole
    /// uncertainties. What all of them share can't be more than the least that one has.
    pub fn at_most(values: impl IntoIterator<Item = Measured>) -> Self {
        let none = Self {
            part: f64::INFINITY,
            shift: f64::INFINITY,
            ..Self::default()
        };
        let least = values.into_iter().fold(none, |least, m| Self {
            // One at zero says nothing about fractions.
            part: match m.value {
                0.0 => least.part,
                value => least.part.min(m.sigma / value.abs()),
            },
            // The zero that the others are measured from has no error of its own, but gives
            // them one.
            shift: match (m.value, m.sigma) {
                (0.0, 0.0) => least.shift,
                (_, sigma) => least.shift.min(sigma),
            },
            ..least
        });
        let known = |amount: f64| if amount.is_finite() { amount } else { 0.0 };
        Self {
            part: known(least.part),
            shift: known(least.shift),
            ..least
        }
    }
}

/// The values along one axis in units of how far they reach, so that sums keep their digits
/// whatever the quantity is measured in.
struct Axis {
    middle: f64,
    reach: f64,
    values: Vec<f64>,
    sigmas: Vec<f64>,
}

impl Axis {
    fn new(given: impl Iterator<Item = Measured> + Clone, common: Common) -> Self {
        let values = given.clone().map(|m| m.value);
        let least = values.clone().fold(f64::INFINITY, f64::min);
        let most = values.clone().fold(f64::NEG_INFINITY, f64::max);
        let (middle, reach) = (0.5 * least + 0.5 * most, 0.5 * most - 0.5 * least);
        let size = if reach > 0.0 { reach } else { 1.0 };
        let own = given.map(|m| {
            let shared = m.value * common.scale;
            (m.sigma.powi(2) - shared.powi(2)).max(0.0).sqrt() / size
        });
        Self {
            middle,
            reach,
            values: values.map(|v| (v - middle) / size).collect(),
            sigmas: believable(own.collect()),
        }
    }

    fn is_exact(&self) -> bool {
        self.sigmas.iter().all(|sigma| *sigma == 0.0)
    }
}

/// Some say that they are far surer than the others: the place that all others are measured
/// from, or the square of a value near zero. The line must not have to go through those, so
/// they count like most.
pub(crate) fn believable(sigmas: Vec<f64>) -> Vec<f64> {
    let mut sorted: Vec<f64> = sigmas.iter().copied().filter(|s| *s > 0.0).collect();
    sorted.sort_by(f64::total_cmp);
    let usual = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    let believed = |sigma: f64| if sigma < 0.1 * usual { usual } else { sigma };
    sigmas.into_iter().map(believed).collect()
}

/// The line of best fit through points in any order, with uncertainties for the scatter about
/// it, for what the points share, and for few points.
///
/// `common` has what is shared along x and along y. In trials with 12 to 150 made-up points,
/// 95 % intervals held 93 to 100 % of the time while the points reached at least three times
/// as far along x as their ± there. [`StraightDoubt::Blurred`] says when they don't.
///
/// The two errors of a point are taken as separate. Where they are not, as in a quantity
/// against its own square, the line leans a little to one side, by less than the scatter.
pub fn straight(
    points: &[Pair],
    common: [Common; 2],
    neighbours: Neighbours,
) -> Result<Straight, StraightError> {
    let is_good = |m: Measured| m.value.is_finite() && m.sigma.is_finite() && m.sigma >= 0.0;
    let is_usable = |p: &Pair| p.time.is_finite() && is_good(p.x) && is_good(p.y);
    if !points.iter().all(is_usable) {
        return Err(StraightError::BadPoint);
    }
    if points.len() < 3 {
        return Err(StraightError::TooFewPoints);
    }
    let mut points = points.to_vec();
    points.sort_by(|a, b| a.time.total_cmp(&b.time));
    let x = Axis::new(points.iter().map(|p| p.x), common[0]);
    let mut y = Axis::new(points.iter().map(|p| p.y), common[1]);
    if x.reach <= 0.0 {
        return Err(StraightError::Upright);
    }
    let is_stated = !(x.is_exact() && y.is_exact());
    if !is_stated || y.reach <= 0.0 && y.is_exact() {
        // All count alike.
        y.sigmas.fill(1.0);
    }
    let slope = match y.reach > 0.0 {
        true => steepness(&x, &y).tan(),
        false => 0.0,
    };
    let (data, meeting, height) = meet(&points, &x, &y, slope);
    let cov = inverse(&meeting.normal()).ok_or(StraightError::Upright)?;
    let link = match neighbours {
        Neighbours::Separate | Neighbours::Stated => 0.0,
        Neighbours::Linked => FOLLOWED_LINK,
    };
    let runs = [data.as_slice()];
    let assumed = Assumed::new(&runs, &[link], &meeting, &cov);
    let together = [&Together::default()];
    let mut scatter = Scatter::new(&runs, &meeting, &cov, data.len() - 2, assumed, &together);
    if is_stated && neighbours == Neighbours::Stated {
        scatter = scatter.at_least_stated();
    }

    let size = if y.reach > 0.0 { y.reach } else { 1.0 };
    let gradient = slope * size / x.reach;
    let intercept = y.middle + height * size - gradient * x.middle;
    let spread = |mix: DVector<f64>| scatter.of(&scatter.shares(&mix));
    let of_gradient = spread(dvector![0.0, size / x.reach]);
    let of_intercept = spread(dvector![size, -x.middle * size / x.reach]);
    // Nobody knows whether other parts make up for each other, so take it that they don't.
    let [along, up] = common;
    let turned = gradient.abs() * ((up.scale - along.scale).abs() + along.part + up.part);
    let moved =
        intercept.abs() * (up.scale.abs() + up.part) + up.shift + (gradient * along.shift).abs();
    let is_linked = [&of_gradient, &of_intercept].map(|s| scatter.is_too_short_for(s));
    let doubts = [
        (is_stated && scatter.misses_by_far(), StraightDoubt::Misses),
        (is_linked.contains(&true), StraightDoubt::Linked),
        (is_blurred(&x), StraightDoubt::Blurred),
    ];
    let doubts = doubts.into_iter().filter(|(is_so, _)| *is_so);
    let found = Straight {
        gradient: Measured::new(gradient, of_gradient.sigma.hypot(turned)),
        intercept: Measured::new(intercept, of_intercept.sigma.hypot(moved)),
        doubts: doubts.map(|(_, doubt)| doubt).collect(),
    };
    match is_good(found.gradient) && is_good(found.intercept) {
        true => Ok(found),
        false => Err(StraightError::Upright),
    }
}

/// Whether the errors along x are a good part of how far the points are spread out there.
fn is_blurred(x: &Axis) -> bool {
    const FAR: f64 = 3.0;
    let n = x.values.len() as f64;
    let mean = x.values.iter().sum::<f64>() / n;
    let spread: f64 = x.values.iter().map(|v| (v - mean).powi(2)).sum();
    let errors: f64 = x.sigmas.iter().map(|sigma| sigma.powi(2)).sum();
    spread < FAR * FAR * errors
}

/// The angle of the best line.
///
/// Turned right round there is one best angle and one worst, at least when all points are
/// equally uncertain. So the best lies beside the best of a few.
fn steepness(x: &Axis, y: &Axis) -> f64 {
    const TRIES: usize = 60;
    const STEP: f64 = PI / TRIES as f64;
    let badness = |angle: f64| badness(x, y, angle);
    let tries = (0..TRIES).map(|k| -0.5 * PI + (k as f64 + 0.5) * STEP);
    let best = tries.min_by(|a, b| badness(*a).total_cmp(&badness(*b)));
    let best = best.expect("there are some");
    let (mut from, mut to) = (best - STEP, best + STEP);
    // Down to the last digits that can still be told apart, a third at a time.
    for _ in 0..80 {
        let third = (to - from) / 3.0;
        if badness(from + third) <= badness(to - third) {
            to -= third;
        } else {
            from += third;
        }
    }
    0.5 * (from + to)
}

/// The sum of the squares of how far the points are from the best line at this angle, each
/// over how uncertain it is in that direction.
fn badness(x: &Axis, y: &Axis, angle: f64) -> f64 {
    let (sin, cos) = angle.sin_cos();
    let each = || {
        let sigmas = x.sigmas.iter().zip(&y.sigmas);
        let weights = sigmas.map(|(sx, sy)| ((cos * sy).powi(2) + (sin * sx).powi(2)).recip());
        let values = x.values.iter().zip(&y.values);
        weights.zip(values.map(|(x, y)| cos * y - sin * x))
    };
    let (weight, sum) = each().fold((0.0, 0.0), |(w, s), (weight, off)| {
        (w + weight, s + weight * off)
    });
    each()
        .map(|(w, off)| w * (off - sum / weight).powi(2))
        .sum()
}

/// The points as the other fits have them, and how high the line is in the middle.
fn meet(points: &[Pair], x: &Axis, y: &Axis, slope: f64) -> (Vec<Datum>, Meeting, f64) {
    let sigmas = x.sigmas.iter().zip(&y.sigmas);
    let sigmas: Vec<f64> = sigmas.map(|(sx, sy)| sy.hypot(slope * sx)).collect();
    let values = x.values.iter().zip(&y.values);
    let off: Vec<f64> = values.map(|(x, y)| y - slope * x).collect();
    let weight: f64 = sigmas.iter().map(|s| s.powi(-2)).sum();
    let height = off
        .iter()
        .zip(&sigmas)
        .map(|(v, s)| v / s.powi(2))
        .sum::<f64>()
        / weight;
    let misses = DVector::from_fn(points.len(), |i, _| (off[i] - height) / sigmas[i]);
    let slopes = DMatrix::from_fn(points.len(), 2, |i, k| match k {
        0 => sigmas[i].recip(),
        // Where the point most likely was, or errors along x would count as reach.
        _ => {
            let back = slope * x.sigmas[i].powi(2) * misses[i] / sigmas[i];
            (x.values[i] + back) / sigmas[i]
        }
    });
    let datum = |(i, p): (usize, &Pair)| Datum {
        time: p.time,
        value: y.values[i],
        sigma: sigmas[i],
    };
    let data = points.iter().enumerate().map(datum).collect();
    (data, Meeting { slopes, misses }, height)
}
