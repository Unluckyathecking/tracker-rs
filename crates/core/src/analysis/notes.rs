//! What the user should know before trusting the numbers.

use super::Row;
use super::runs::{Used, is_wanted};
use crate::project::{Project, TrackedObject};
use std::collections::{BTreeMap, BTreeSet};

/// Growth of the object that is worth a warning.
const RESIZED: f64 = 1.1;

/// Error of the scale that is worth a warning.
const LOOSE: f64 = 0.01;

pub(super) fn notes(
    project: &Project,
    object: &TrackedObject,
    used: &Used,
    rows: &[Row],
) -> Vec<String> {
    if object.marks.is_empty() {
        return Vec::new();
    }
    [
        unscaled(project),
        unknown_rate(project),
        misplaced(used),
        left_out(object),
        gaps(project, object, rows),
        lost_at_end(project, object, rows),
        restarted(rows),
        without_speed(rows),
        resized(used),
        loose_scale(project),
        project.calibration.about_marks(),
        beyond_marks(project, used),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// `1 frame` or `2 frames`.
fn counted(n: usize, thing: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {thing}{s}")
}

fn unscaled(project: &Project) -> Option<String> {
    let scaled = project.calibration.scale.is_some();
    (!scaled).then(|| "No scale is set, so lengths are in pixels.".into())
}

fn unknown_rate(project: &Project) -> Option<String> {
    let ignored = project.filmed_at.is_some() && project.clip.rate <= 0.0;
    ignored.then(|| {
        "This video does not say how fast it plays, so the rate it was filmed at was not used."
            .into()
    })
}

fn misplaced(used: &Used) -> Option<String> {
    (used.misplaced > 0).then(|| {
        let points = counted(used.misplaced, "point");
        format!("{points} could not be placed on the axes, so they are not used. Check the scale.")
    })
}

fn left_out(object: &TrackedObject) -> Option<String> {
    let marks = &object.marks;
    let n = object
        .left_out
        .iter()
        .filter(|f| marks.contains_key(f))
        .count();
    (n > 0).then(|| format!("You left out {}.", counted(n, "point")))
}

fn gaps(project: &Project, object: &TrackedObject, rows: &[Row]) -> Option<String> {
    let missing: usize = rows
        .windows(2)
        .map(|pair| missing_between(project, object, pair[0], pair[1]))
        .sum();
    (missing > 0).then(|| {
        let (frames, have) = (
            counted(missing, "frame"),
            if missing == 1 { "has" } else { "have" },
        );
        format!("{frames} between the first and last point {have} no position.")
    })
}

/// Frames between two neighbouring points where the object should have been found.
/// Tracking looks in every frame, but nobody marks every frame by hand.
fn missing_between(project: &Project, object: &TrackedObject, a: Row, b: Row) -> usize {
    let between = a.frame + 1..b.frame;
    let wanted = |frame: &&usize| project.range.is_none_or(|range| range.uses(**frame));
    if a.by_hand && b.by_hand {
        0
    } else if a.by_hand || b.by_hand {
        let missed = object.missed.range(between);
        missed.filter(|f| is_wanted(project, object, **f)).count()
    } else {
        let step = project.range.map_or(1, |range| range.step.get());
        let left_out = object.left_out.range(between).filter(wanted).count();
        // Counted without stepping through them, as the numbers come from a file.
        ((b.frame - a.frame) / step).saturating_sub(1 + left_out)
    }
}

fn lost_at_end(project: &Project, object: &TrackedObject, rows: &[Row]) -> Option<String> {
    let after = rows.last().map_or(0, |row| row.frame);
    let lost = object
        .missed
        .range(after..)
        .filter(|f| !object.marks.contains_key(f) && is_wanted(project, object, **f));
    let n = lost.count();
    (n > 0).then(|| {
        format!(
            "The object was not found in the last {} searched, after frame {after}.",
            counted(n, "frame")
        )
    })
}

fn restarted(rows: &[Row]) -> Option<String> {
    let runs: BTreeSet<u32> = rows.iter().filter_map(|row| row.run).collect();
    (runs.len() > 1).then(|| {
        format!(
            "The object was clicked again {}. Positions can jump by about a pixel there. \
             Speeds, accelerations and curves allow for it.",
            counted(runs.len() - 1, "time")
        )
    })
}

fn without_speed(rows: &[Row]) -> Option<String> {
    let n = rows
        .iter()
        .filter(|row| row.state.velocity.is_none())
        .count();
    (n > 0).then(|| {
        format!(
            "{} no speed or acceleration. That takes three followed from the same click, or \
             three placed by hand.",
            if n == 1 {
                "1 point has".into()
            } else {
                format!("{n} points have")
            }
        )
    })
}

/// Each click judges the size afresh, so sizes are only compared within a run.
fn resized(used: &Used) -> Option<String> {
    let mut sizes: BTreeMap<u32, (f64, f64)> = BTreeMap::new();
    for point in &used.points {
        if let Some(run) = point.run {
            let r = point.mark.radius;
            let (small, big) = sizes.entry(run).or_insert((r, r));
            (*small, *big) = (small.min(r), big.max(r));
        }
    }
    let most = sizes
        .values()
        .map(|(small, big)| big / small)
        .fold(1.0, f64::max);
    (most > RESIZED && most.is_finite()).then(|| {
        format!(
            "The object's size changed by {:.0} %. If it moved towards or away from the camera, \
             lengths are wrong by about as much.",
            100.0 * (most - 1.0)
        )
    })
}

fn loose_scale(project: &Project) -> Option<String> {
    let error = project.calibration.scale_uncertainty();
    let is_marked = !project.calibration.marks_between.is_empty();
    let percent = 196.0 * error;
    (error > LOOSE).then(|| {
        if is_marked {
            format!(
                "The scale could be out by {percent:.1} % in part of the picture, judging by the \
                 marks on the ruler. Point the camera squarely at it, and mark more of it."
            )
        } else {
            format!(
                "The scale is short in the picture, so every length could be out by \
                 {percent:.1} %. Use something longer if you can."
            )
        }
    })
}

fn beyond_marks(project: &Project, used: &Used) -> Option<String> {
    let mut places = used.points.iter().map(|point| point.mark.pixel);
    project.calibration.is_beyond_marks(&mut places).then(|| {
        "The object went further from the middle of the picture than the marks on the ruler. \
         Lengths out there could be wrong by more than their uncertainty."
            .into()
    })
}
