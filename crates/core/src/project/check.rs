//! Whether a project makes sense, whoever wrote it.
//!
//! The limits are far wider than anything filmed. They are there because larger
//! numbers overflow when squared, and a result made from one looks like any other.

use super::{Clip, FitChoice, Mark, Project, TrackedObject};
use crate::calibration::{Calibration, Scale};
use crate::geom::{Cov2, Point};
use std::ops::RangeInclusive;

/// The largest picture side the program reads.
const MAX_SIDE: usize = 16_384;

/// Frames a second, from one in thirty years to light crossing an atom.
pub(super) const RATES: RangeInclusive<f64> = 1e-9..=1e18;

/// Thirty years either way.
const TIMES: RangeInclusive<f64> = -1e9..=1e9;

/// In whatever unit was chosen.
const LENGTHS: RangeInclusive<f64> = 1e-18..=1e18;

/// Kilograms, from an electron to a galaxy.
const MASSES: RangeInclusive<f64> = 1e-31..=1e45;

/// How far outside the picture a point can be, in pictures.
const OUTSIDE: f64 = 10.0;

/// What is wrong with a project, in words.
pub(super) fn check(project: &Project) -> Result<(), String> {
    let clip = &project.clip;
    let side = 1..=MAX_SIDE;
    need(
        side.contains(&clip.width) && side.contains(&clip.height) && clip.frames > 0,
        "The size of its video is impossible.",
    )?;
    need(
        clip.rate == 0.0 || RATES.contains(&clip.rate),
        "The frame rate of its video is impossible.",
    )?;
    need(
        project.filmed_at.is_none_or(|rate| RATES.contains(&rate)),
        "The rate it was filmed at is impossible.",
    )?;
    need(
        TIMES.contains(&project.time_origin),
        "The time it counts from is impossible.",
    )?;
    need(
        project
            .range
            .is_none_or(|r| r.start <= r.end && r.end < clip.frames),
        "Its first and last frames do not fit its video.",
    )?;
    need(
        is_sound_calibration(&project.calibration, clip),
        "Its scale or axes are impossible.",
    )?;
    project
        .objects
        .iter()
        .try_for_each(|object| check_object(object, clip))
}

fn need(good: bool, problem: &str) -> Result<(), String> {
    good.then_some(()).ok_or_else(|| problem.to_owned())
}

/// A scale can still be of no use, as when both its ends are in one place. That is
/// for `Calibration::mapping` to say.
fn is_sound_calibration(calibration: &Calibration, clip: &Clip) -> bool {
    let lens = calibration.lens;
    let near = |points: &[Point]| points.iter().all(|p| is_near(*p, clip));
    let scale = match calibration.scale {
        None => true,
        Some(Scale::Line { a, b, length }) => near(&[a, b]) && LENGTHS.contains(&length),
        Some(Scale::Rectangle {
            corners,
            width,
            height,
        }) => near(&corners) && LENGTHS.contains(&width) && LENGTHS.contains(&height),
    };
    scale
        && near(&[lens.centre, calibration.origin])
        && (1e-3..=1e6).contains(&lens.half_diagonal)
        && (-10.0..=10.0).contains(&lens.bulge)
        && (-1e6..=1e6).contains(&calibration.angle)
}

fn check_object(object: &TrackedObject, clip: &Clip) -> Result<(), String> {
    let last = [
        object.marks.last_key_value().map(|(frame, _)| frame),
        object.missed.last(),
        object.left_out.last(),
    ];
    need(
        last.into_iter().flatten().all(|f| *f < clip.frames),
        "It mentions a frame that its video does not have.",
    )?;
    need(
        object
            .mass
            .is_none_or(|m| MASSES.contains(&m.value) && (0.0..=*MASSES.end()).contains(&m.sigma)),
        "The mass of an object is impossible.",
    )?;
    need(
        object.fit.is_none_or(is_sound_choice),
        "The times of a fit are impossible.",
    )?;
    if let Some((frame, _)) = object.marks.iter().find(|(_, m)| !is_sound(m, clip)) {
        return Err(format!("The position in frame {frame} is impossible."));
    }
    let times = || object.marks.values().map(|m| m.time);
    need(
        times().zip(times().skip(1)).all(|(a, b)| a < b),
        "Its positions are not in order of time.",
    )
}

fn is_sound_choice(choice: FitChoice) -> bool {
    choice
        .between
        .is_none_or(|(from, to)| TIMES.contains(&from) && TIMES.contains(&to) && from <= to)
}

fn is_near(point: Point, clip: &Clip) -> bool {
    let within = |at: f64, side: usize| {
        let side = side as f64;
        (-OUTSIDE * side..=(1.0 + OUTSIDE) * side).contains(&at)
    };
    within(point.x, clip.width) && within(point.y, clip.height)
}

fn is_sound(mark: &Mark, clip: &Clip) -> bool {
    // An uncertainty as large as the picture says nothing.
    let across = (clip.width as f64).hypot(clip.height as f64);
    let variances = 0.0..=across * across;
    let Cov2 { xx, xy, yy } = mark.cov;
    TIMES.contains(&mark.time)
        && is_near(mark.pixel, clip)
        && variances.contains(&xx)
        && variances.contains(&yy)
        // Allowing for rounding, two errors cannot share more than they have.
        && xy * xy <= xx * yy + 1e-9 * xx.max(yy).powi(2)
        && (0.0..=across).contains(&mark.radius)
}
