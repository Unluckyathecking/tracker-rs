//! The circle that an object went round.
//!
//! Its points are not like clicks. All that were followed from one click share the error of
//! that click, and each is off in nearly the same way as the one before. Many of them would
//! seem to settle a circle far better than they do.

use super::runs::UNDERSTATED;
use super::{Analysis, Row, Shift};
use crate::geom::{Cov2, Measured, Point};
use crate::kinematics::{FOLLOWED_LINK, Vector};
use crate::measure::{Circle, MeasureError, fit_circle};
use nalgebra::Matrix3;
use std::f64::consts::SQRT_2;
use std::ops::Range;

/// Points that are off together say as much as fewer that are not. This is how much larger
/// the variance of anything worked out from many can be, for the strongest link that places
/// followed from picture to picture are taken to have.
const LINKED: f64 = (1.0 + FOLLOWED_LINK) / (1.0 - FOLLOWED_LINK);

/// No followed place is better than this share of a click.
const BEST: f64 = 0.02;

/// Points count as separate when they are this many times further apart than their errors, as
/// for clicks.
const APART: f64 = 14.0;

/// How many errors of a click apart the places from separate clicks can be by chance.
const FAR_APART: f64 = 3.0;

impl Analysis {
    /// The best circle through these rows, with its centre counted from the zero of the axes.
    ///
    /// The uncertainties allow for the error of the click that a run was followed from, both
    /// if it stays on one side of the object and if it goes round with it, as on a turntable.
    /// They also allow for the mark that is zero and for the scale.
    pub fn circle(&self, rows: Range<usize>) -> Result<Circle, MeasureError> {
        let used = self.rows.get(rows.clone()).unwrap_or_default();
        let place = |row: &Row| {
            let place = row.state.position;
            Point::new(place.x.value, place.y.value)
        };
        let points: Vec<(Point, Cov2)> = used
            .iter()
            .map(|row| (place(row), own_error(row)))
            .collect();
        if points.len() < 3 {
            return Err(MeasureError::TooFewPoints);
        }
        if !has_three_apart(&points) {
            return Err(MeasureError::TooCrowded);
        }
        let best = fit_circle(&points)?;
        // The mark that is zero is as rough as the others.
        let zero = self.rows.iter().find(|r| self.zero.frame == Some(r.frame));
        let scatter = zero.map_or(self.zero.scatter, |row| {
            let rough = |given: f64| Measured::new(0.0, given * best.roughness());
            let own = own_error(row);
            Vector {
                x: rough(own.xx.sqrt()),
                y: rough(own.yy.sqrt()),
            }
        });
        let shared = self.shared_from(scatter);
        let shared = shared.ok_or(MeasureError::OutOfReach)?;
        let by = |shift: &[Shift], k: usize| {
            let [x, y, ..] = shift[rows.start + k].0;
            Point::new(x, y)
        };
        // Those of the scale come last.
        let scales = if self.marked.is_empty() {
            1
        } else {
            self.marked.pairs()
        };
        let (clicks, scale) = shared.split_at(shared.len() - scales);

        let mut placing = best.own(|k| used[k].run.map_or(1.0, |_| LINKED));
        for shift in clicks {
            placing += best.moved(|k| by(shift, k));
        }
        let mut runs: Vec<u32> = used.iter().filter_map(|row| row.run).collect();
        runs.sort_unstable();
        runs.dedup();
        for run in &runs {
            // The click was off the middle, and that spot goes round with the object.
            let turned = |k: usize, way: &dyn Fn(Point) -> Point| {
                let is_in = used[k].run == Some(*run);
                let error = if is_in { click(&used[k]) } else { 0.0 };
                let own = way(best.outward(points[k].0)) * error;
                // Everything counts from the zero, so that is off as well.
                let zero = way(best.outward(Point::default())) * error;
                own - zero * f64::from(self.zero.run == Some(*run))
            };
            placing += best.moved(|k| turned(k, &|p| p));
            placing += best.moved(|k| turned(k, &|p| Point::new(-p.y, p.x)));
        }
        let scale = scale.iter().fold(Matrix3::zeros(), |sum, shift| {
            sum + best.moved(|k| by(shift, k))
        });
        let scale = best.centre_and_radius_cov(scale);
        // A click shows nothing finer than its own error, so nor does what follows it. Places
        // followed from several clicks lie as far apart as those.
        let clicks = if runs.len() > 1 { FAR_APART } else { 1.0 };
        let least = clicks * used.iter().map(click).fold(0.0, f64::max);
        best.circle(placing, scale, least)
    }
}

/// In real units, the error of the click that a row was followed from.
fn click(row: &Row) -> f64 {
    row.click.x.sigma.hypot(row.click.y.sigma) / SQRT_2
}

/// How far off a row is on its own. How far places scatter about a circle tells more of that
/// than how far they scatter about the short curves that speeds come from, as a quick turn
/// bends too much for those.
fn own_error(row: &Row) -> Cov2 {
    let more = row.run.map_or(1.0, |_| UNDERSTATED);
    let error = |given: Measured| (more * given.sigma).max(BEST * click(row)).powi(2);
    Cov2 {
        xx: error(row.given.x),
        xy: 0.0,
        yy: error(row.given.y),
    }
}

/// Whether three of the points are clearly separate. A long track has too many to try all.
fn has_three_apart(points: &[(Point, Cov2)]) -> bool {
    type Known = (Point, Cov2);
    let far = |a: &Known, b: &Known| a.0.distance(b.0);
    let furthest = |from: &dyn Fn(&Known) -> f64| {
        let all = points.iter();
        all.max_by(|a, b| from(a).total_cmp(&from(b)))
    };
    let Some(first) = points.first() else {
        return false;
    };
    let second = furthest(&|p| far(p, first)).unwrap_or(first);
    let third = furthest(&|p| far(p, first).min(far(p, second))).unwrap_or(first);
    let apart = |a: &Known, b: &Known| far(a, b) > APART * (a.1 + b.1).sigma_max();
    apart(first, second) && apart(first, third) && apart(second, third)
}
