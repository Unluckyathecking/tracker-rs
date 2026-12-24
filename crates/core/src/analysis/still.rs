//! An object that hardly moved while it was followed.
//!
//! It is often not the object at all. A click can take hold of what is behind it, and that is
//! followed without a fault.

use super::UNLIKELY;
use super::runs::{ENOUGH, UNDERSTATED};
use crate::geom::Point;
use crate::project::{Mark, TrackedObject};
use std::collections::BTreeMap;

/// The places found for something at rest spread over less than this many standard errors,
/// up to a hundred of them or so.
const ERRORS: f64 = 8.0;

/// Whether an object was followed for a while, and no mark shows it anywhere else than its
/// run began. `click` is the error of a click in pixels.
///
/// This only helps with a camera that stands still. If the picture shakes by more than the
/// limit, or a single mark lies further off, nothing is told.
///
/// Every mark counts, even those that are not used. Something that rests in the part of the
/// video that is used, and moves in another, is no mistake.
pub(super) fn hardly_moved(object: &TrackedObject, click: f64) -> bool {
    // Runs are not compared. Whoever clicks a fast ball again and again, and gets what is
    // behind it each time, has runs in different places. Places put by hand count as one run.
    let mut runs: BTreeMap<Option<u32>, Vec<&Mark>> = BTreeMap::new();
    for mark in object.marks.values() {
        runs.entry(mark.run).or_default().push(mark);
    }
    // A mark alone in its run shows no motion by itself, so it counts with those places too.
    let (alone, mut runs): (BTreeMap<_, _>, BTreeMap<_, _>) = runs
        .into_iter()
        .partition(|(run, marks)| run.is_some() && marks.len() == 1);
    for mark in alone.into_values().flatten() {
        runs.entry(None).or_default().push(mark);
    }
    let was_followed = runs
        .iter()
        .any(|(run, marks)| run.is_some() && marks.len() >= ENOUGH);
    was_followed
        && runs.iter().all(|(run, marks)| {
            let limit = match run {
                Some(_) => click.max(ERRORS * UNDERSTATED * usual_error(marks)),
                None => UNLIKELY * click,
            };
            extent(marks) <= limit
        })
}

/// From corner to corner of the smallest upright box around the marks. Unlike the way from the
/// first to the last, it sees a swing that ends where it began.
fn extent(marks: &[&Mark]) -> f64 {
    let side = |along: fn(Point) -> f64| {
        let places = || marks.iter().map(|mark| along(mark.pixel));
        places().fold(f64::NEG_INFINITY, f64::max) - places().fold(f64::INFINITY, f64::min)
    };
    side(|place| place.x).hypot(side(|place| place.y))
}

/// The middle one of the errors that tracking states. It states none for the click.
fn usual_error(marks: &[&Mark]) -> f64 {
    let errors = marks.iter().map(|mark| mark.cov.sigma_max());
    let mut errors: Vec<f64> = errors.filter(|error| *error > 0.0).collect();
    errors.sort_by(f64::total_cmp);
    errors.get(errors.len() / 2).copied().unwrap_or(0.0)
}
