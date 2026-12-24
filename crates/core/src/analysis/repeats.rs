//! Pictures that a video shows again in place of new ones.
//!
//! Some phones and programs do this and still write even times. The times then give no
//! sign of it, but the object stands still for one step and moves on as before. Where many
//! come close together, the times after them have been found one frame out.

use super::runs::Point;

/// The still step is shorter than this share of the steps before and after.
const STILL: f64 = 0.25;
/// Those steps are at least this long in pixels, and in standard errors of a place. A
/// slower object seems to stand still by chance.
const PIXELS: f64 = 1.0;
const ERRORS: f64 = 8.0;
/// So many within so many frames are hardly ever chance.
const SEVERAL: usize = 3;
const FRAMES: usize = 30;

pub(super) fn note(points: &[Point]) -> Option<String> {
    let still: Vec<usize> = points
        .windows(4)
        .filter(|four| is_still_between(four))
        .map(|four| four[2].frame)
        .collect();
    // One far ahead of the rest says nothing about the times there.
    let first = still
        .windows(SEVERAL)
        .find(|frames| frames[SEVERAL - 1] - frames[0] <= FRAMES)?[0];
    Some(format!(
        "The object stands still for one frame and then moves on {} times. Several of these come \
         close together from frame {first}. The video probably repeats pictures there, or its \
         compression froze the object. If so, speeds near them are wrong, and times after them \
         may be one frame out. No uncertainty covers this, not even that of a period.",
        still.len()
    ))
}

/// Whether the object stood still from the second of four points to the third, and went on
/// the same way.
fn is_still_between(four: &[Point]) -> bool {
    let steps = [0, 1, 2].map(|k| four[k + 1].mark.pixel - four[k].mark.pixel);
    let [before, between, after] = steps.map(|step| step.length());
    let cov = four[2].mark.cov;
    let error = ((cov.xx + cov.yy) / 2.0).sqrt();
    let least = before.min(after);
    let along = steps[0].x * steps[2].x + steps[0].y * steps[2].y;
    is_even(four)
        && least > PIXELS.max(ERRORS * error)
        && between < STILL * least
        && along > 0.7 * before * after
}

/// Whether the steps took about as long as each other. A short one moves less.
fn is_even(four: &[Point]) -> bool {
    let times = [0, 1, 2].map(|k| four[k + 1].mark.time - four[k].mark.time);
    let longest = times.into_iter().fold(0.0, f64::max);
    times.into_iter().all(|time| time > 0.6 * longest)
}
