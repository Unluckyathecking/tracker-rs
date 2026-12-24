//! What the user should know before trusting the numbers.

use super::Row;
use super::runs::{Used, is_wanted};
use crate::geom::Measured;
use crate::project::{Project, TrackedObject, quoted};
use crate::table::{Decimal, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Growth of the object that is worth a warning.
const RESIZED: f64 = 1.1;

/// Error of the scale that is worth a warning.
const LOOSE: f64 = 0.01;

/// Points followed from one click that show how far out speeds can be.
const ENOUGH: usize = 10;

/// Stretches of frames to name in one note.
const NAMED: usize = 3;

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
        zero_elsewhere(project, object, rows),
        gaps(project, object, rows),
        lost_at_end(project, object, rows),
        restarted(rows),
        without_speed(rows),
        sudden(rows),
        short(rows),
        resized(used),
        loose_scale(project),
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

/// Why the table does not start from nothing, if the user did not choose that.
fn zero_elsewhere(project: &Project, object: &TrackedObject, rows: &[Row]) -> Option<String> {
    let (owner, frame, first) = project.first_mark()?;
    rows.first()?;
    let own = object.marks.get(&frame);
    let used = own.filter(|_| !object.left_out.contains(&frame));
    let time = project.time_origin.is_none() && used.is_none();
    let place =
        project.calibration.origin.is_none() && used.is_none_or(|own| own.pixel != first.pixel);
    let what = match (time, place) {
        (true, true) => "Time and place count",
        (true, false) => "Time counts",
        (false, true) => "Place counts",
        (false, false) => return None,
    };
    Some(if own == Some(first) {
        format!("{what} from the first point, in frame {frame}, though you left it out.")
    } else {
        let name = quoted(&owner.name);
        format!("{what} from the first mark of another object, {name}, in frame {frame}.")
    })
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
    let often = match runs.len() {
        0 | 1 => return None,
        2 => "once".into(),
        n => counted(n - 1, "time"),
    };
    Some(format!(
        "The object was clicked again {often}. Positions can jump by about a pixel there. \
         Speeds, accelerations and curves allow for it."
    ))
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

/// Not every sudden change is found, so having no note about one says nothing.
fn sudden(rows: &[Row]) -> Option<String> {
    let named = |part: &&[Row]| match (part[0].frame, part[part.len() - 1].frame) {
        (from, to) if from == to => from.to_string(),
        (from, to) => format!("{from} to {to}"),
    };
    let near: Vec<&[Row]> = rows
        .chunk_by(|a, b| a.is_sudden == b.is_sudden)
        .filter(|alike| alike[0].is_sudden)
        .collect();
    let mut frames: Vec<String> = near.iter().take(NAMED).map(named).collect();
    let more = near.len().saturating_sub(NAMED);
    if more > 0 {
        frames.push(counted(more, "more place"));
    }
    let last = frames.pop()?;
    let list = if frames.is_empty() {
        last
    } else {
        format!("{} and {last}", frames.join(", "))
    };
    Some(format!(
        "The motion seems to change suddenly in frames {list}, so the speeds and accelerations \
         there, and their uncertainties, are not reliable. Fit the parts before and after \
         separately."
    ))
}

fn short(rows: &[Row]) -> Option<String> {
    let mut runs: BTreeMap<u32, usize> = BTreeMap::new();
    let with_speed = rows.iter().filter(|row| row.state.velocity.is_some());
    for run in with_speed.filter_map(|row| row.run) {
        *runs.entry(run).or_default() += 1;
    }
    let fewest = runs.into_values().min().filter(|n| *n < ENOUGH)?;
    Some(format!(
        "Only {fewest} points were followed from one click. That is too few to judge how far \
         out the speeds and accelerations there can be. Follow the object for longer if you can."
    ))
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
            "The object looked {:.0} % bigger in some frames than in others. Check whether it \
             moved towards or away from the camera. A lens can also cause this near the edges of \
             the picture.",
            100.0 * (most - 1.0)
        )
    })
}

fn loose_scale(project: &Project) -> Option<String> {
    let error = project.calibration.scale_uncertainty();
    (error > LOOSE).then(|| {
        format!(
            "The scale is short in the picture, so every length could be out by {:.1} %. Use \
             something longer if you can.",
            196.0 * error
        )
    })
}

/// `run` has at least one row, all placed by one click or each by its own.
pub(super) fn off_the_curve(run: &[&Row], offset: Measured, unit: &str) -> String {
    let (first, last) = (run[0], run[run.len() - 1]);
    let which = if run.len() == 1 {
        format!("The point in frame {} lies", first.frame)
    } else {
        let kind = if run.iter().all(|row| row.by_hand) {
            "points placed by hand"
        } else if first.run.is_none() {
            "separate points"
        } else {
            "points"
        };
        let (from, to) = (first.frame, last.frame);
        format!("The {kind} from frame {from} to {to} lie")
    };
    let size = Measured::new(offset.value.abs(), offset.sigma);
    let size = Value::measured(size).map_or(String::new(), |v| v.rounded(Decimal::Point));
    format!(
        "{which} {size} {unit} off the curve, more than small errors in clicking would cause. \
         Try another curve, or check that every click was on the same part of the object."
    )
}
