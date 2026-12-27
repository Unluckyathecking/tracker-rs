//! Where an object may have been in a gap. Nothing that fits, differentiates or averages
//! sees any of this.

use super::model::Gap;
use crate::model::{Estimated, Session};
use tracker_core::analysis::{Quantity, Row};
use tracker_core::gaps::{LEAST_SIDE, Outcome, fill};
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::kinematics::{Sample, State, Vector};

/// Longest gap to estimate, in missing frames.
const LONGEST: usize = 50;

/// Points to use on each side of one. Further ones say nothing about a gap this long.
const SIDE: usize = 60;

const TOO_LONG: &str =
    "This gap is too long to estimate. Place the missing points by hand, or leave the gap.";

const TWO_CLICKS: &str = "The points before and after this gap come from different clicks, so they \
     can be about a pixel apart, and an estimate could be wrong. Place the missing points by hand \
     instead.";

const UNEVEN: &str = "The picture is corrected with a rectangle, a straight edge or marks along a \
     ruler, and the uncertainty of an estimate cannot allow for their errors yet. Place the \
     missing points by hand instead.";

const NOT_PLACED: &str =
    "The places in this gap could not be worked out. Check the scale and the axes.";

const BOUNCED: &str = "A bounce is marked in this gap, so the points on one side of it say nothing \
     about the other. Place the missing points by hand instead.";

pub const NOT_MEASURED: &str = "These are estimates, not measurements. They take the motion to be \
     smooth. If something touched the object in the gap, they can be wrong without any sign of it.";

/// An estimate for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// On the video.
    pub pixel: Point,
    pub at: Estimated,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// One for each missing frame.
    pub places: Vec<Place>,
    /// What to be wary of. Show it wherever the places are.
    pub warning: String,
    /// The motion beside the gap leaves room for a bounce or a collision in it.
    pub is_doubtful: bool,
}

/// Estimate where the chosen object was in a gap, or say why that is not safe.
pub fn estimate(session: &Session, gap: &Gap) -> Result<Found, String> {
    let (project, analysis) = (session.project(), session.analysis());
    if gap.missing > LONGEST {
        return Err(TOO_LONG.into());
    }
    // It is one fraction of every length, unless something corrects the picture.
    if !analysis.scale_error.is_finite() {
        return Err(UNEVEN.into());
    }
    let (last, samples) = beside(&analysis.rows, gap)?;
    let frames: Vec<usize> = gap.frames(session).collect();
    let (from, scale) = (project.zero().time, project.time_scale());
    let times: Vec<f64> = frames
        .iter()
        .map(|frame| (session.clip.time(*frame) - from) * scale)
        .collect();
    let outcome = fill(&samples, &times).pop().ok_or(NOT_PLACED)?.outcome;
    let note = outcome.note();
    let (filling, is_doubtful) = match outcome {
        Outcome::Filled(filling) => (filling, false),
        Outcome::Doubtful(filling) => (filling, true),
        Outcome::Refused(why) => return Err(why.to_string()),
    };
    let mapping = project.mapping().map_err(|why| why.to_string())?;
    let place = |(frame, filled): (&usize, &tracker_core::gaps::Filled)| {
        let video_time = session.clip.time(*frame);
        // As if it had been measured, but with no speed. The error of the click is the
        // same all along a run, so it comes from the last point before the gap.
        let mut row = *last;
        row.frame = *frame;
        row.video_time = video_time;
        row.state = State {
            time: filled.time,
            position: Vector {
                x: Measured::new(filled.position.x, filled.cov.sigma_x()),
                y: Measured::new(filled.position.y, filled.cov.sigma_y()),
            },
            velocity: None,
            acceleration: None,
        };
        let pixel = mapping.to_pixel(filled.position);
        Some(Place {
            pixel: Some(pixel).filter(|pixel| pixel.is_finite())?,
            at: Estimated {
                frame: *frame,
                video_time,
                time: filled.time,
                x: analysis.value(&row, Quantity::X)?,
                y: analysis.value(&row, Quantity::Y)?,
                is_guess: is_doubtful,
            },
        })
    };
    let places = frames.iter().zip(&filling.points).map(place);
    let places: Vec<Place> = places.collect::<Option<_>>().ok_or(NOT_PLACED)?;
    if places.len() != frames.len() {
        return Err(NOT_PLACED.into());
    }
    Ok(Found {
        places,
        warning: note.unwrap_or_else(|| NOT_MEASURED.into()),
        is_doubtful,
    })
}

/// The last point before a gap, and the points to judge the motion by. They must share the
/// error of one click, and nobody may still have to check them: one wrong place would
/// carry the estimates off with it.
fn beside<'a>(rows: &'a [Row], gap: &Gap) -> Result<(&'a Row, Vec<Sample>), String> {
    let end = rows.partition_point(|row| row.frame <= gap.after);
    let (before, after) = rows.split_at(end);
    let (Some(last), Some(next)) = (before.last(), after.first()) else {
        return Err(NOT_PLACED.into());
    };
    if last.run.is_none() || last.run != next.run {
        return Err(TWO_CLICKS.into());
    }
    if last.part != next.part {
        return Err(BOUNCED.into());
    }
    let is_alike = |row: &&Row| row.run == last.run && row.part == last.part;
    // Each from the gap outwards.
    let before: Vec<&Row> = before.iter().rev().filter(is_alike).take(SIDE).collect();
    let after: Vec<&Row> = after.iter().filter(is_alike).take(SIDE).collect();
    let nearest = |side: &[&'a Row]| side.iter().take(LEAST_SIDE).copied().collect::<Vec<_>>();
    // With fewer there is no estimate, so checking them would be in vain.
    let can_do = before.len().min(after.len()) >= LEAST_SIDE;
    if can_do {
        let nearest = nearest(&before).into_iter().rev().chain(nearest(&after));
        if let Some(why) = unchecked(nearest) {
            return Err(why);
        }
    }
    let checked = |side: Vec<&'a Row>| {
        side.into_iter()
            .take_while(move |row| !can_do || !row.to_check)
    };
    let mut near: Vec<&Row> = checked(before).collect();
    near.reverse();
    near.extend(checked(after));
    Ok((last, near.into_iter().map(sample).collect()))
}

/// Following often goes wrong just before it loses the object, which is where gaps are.
/// All places of a fast object are to check, and each has to be looked at by itself, so
/// this asks for no more than are needed.
fn unchecked<'a>(rows: impl Iterator<Item = &'a Row>) -> Option<String> {
    let frames = rows.filter(|row| row.to_check).map(|row| row.frame);
    let frames: Vec<usize> = frames.collect();
    Some(match frames[..] {
        [] => return None,
        [one] => format!(
            "The place in frame {one} may be wrong, and nobody has checked it. Press Done, check \
             it, then estimate this gap."
        ),
        [first, .., last] => format!(
            "Some places from frame {first} to {last} may be wrong, and nobody has checked them. \
             Press Done, check them, then estimate this gap."
        ),
    })
}

fn sample(row: &Row) -> Sample {
    let Vector { x, y } = row.state.position;
    Sample {
        time: row.state.time,
        position: Point::new(x.value, y.value),
        cov: Cov2 {
            xx: x.sigma * x.sigma,
            xy: 0.0,
            yy: y.sigma * y.sigma,
        },
    }
}
