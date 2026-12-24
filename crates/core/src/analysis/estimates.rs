//! Where an object may have been in a gap. Nothing that fits, differentiates or
//! averages sees any of this.

use super::{Analysis, Gap, Quantity, Row};
use crate::gaps::{Filled, Outcome, fill};
use crate::geom::{Cov2, Measured, Point};
use crate::kinematics::{Sample, State, Vector};
use crate::project::{Project, TrackedObject};

/// Longest gap to estimate, in missing frames.
const LONGEST: usize = 50;

/// Points to use on each side of one. Further ones say nothing about a gap this long.
const SIDE: usize = 60;

const TOO_LONG: &str =
    "This gap is too long to estimate. Place the missing points by hand, or leave the gap.";

const TWO_CLICKS: &str = "The points before and after this gap come from different clicks, so they \
     can be about a pixel apart, and an estimate could be wrong. Place the missing points by hand \
     instead.";

const RULER: &str = "The scale comes from marks along a ruler, and the uncertainty of an estimate \
     cannot allow for their errors yet. Place the missing points by hand instead.";

const BOUNCED: &str = "There is a bounce in this gap, so the motion in it is not smooth. Place the \
     missing points by hand instead.";

const NOT_PLACED: &str =
    "The places in this gap could not be worked out. Check the scale and the axes.";

const NOT_MEASURED: &str = "These are estimates, not measurements. They take the motion to be \
     smooth. If something touched the object in the gap, they can be wrong without any sign of it.";

/// An estimate for one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub frame: usize,
    /// On the video.
    pub pixel: Point,
    /// As if it had been measured, but with no speed. Kept in here, so that nobody
    /// takes it for a row of the table.
    row: Row,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Estimates {
    /// One for each missing frame.
    pub points: Vec<Estimate>,
    /// What to be wary of. Show it wherever the points are.
    pub warning: String,
    /// The motion beside the gap leaves room for a bounce or a collision in it.
    pub is_doubtful: bool,
}

impl Estimate {
    /// In seconds, as in the table.
    pub fn time(&self) -> f64 {
        self.row.state.time
    }
}

impl Analysis {
    /// Estimate where the object was in a gap, or say why that is not safe. `time_of`
    /// gives the time of a frame in the video.
    pub fn estimate(
        &self,
        project: &Project,
        object: &TrackedObject,
        gap: &Gap,
        time_of: impl Fn(usize) -> f64,
    ) -> Result<Estimates, String> {
        if gap.missing > LONGEST {
            return Err(TOO_LONG.into());
        }
        if !self.marked.is_empty() {
            return Err(RULER.into());
        }
        let (last, samples) = self.beside(gap)?;
        let frames: Vec<usize> = gap.frames(project, object).collect();
        let (from, scale) = (project.zero().time, project.time_scale());
        let times: Vec<f64> = frames
            .iter()
            .map(|frame| (time_of(*frame) - from) * scale)
            .collect();
        let outcome = fill(&samples, &times).pop().ok_or(NOT_PLACED)?.outcome;
        let note = outcome.note();
        let (filling, is_doubtful) = match outcome {
            Outcome::Filled(filling) => (filling, false),
            Outcome::Doubtful(filling) => (filling, true),
            Outcome::Refused(why) => return Err(why.to_string()),
        };
        let mapping = project.mapping().map_err(|why| why.to_string())?;
        let point = |(frame, filled): (&usize, &Filled)| Estimate {
            frame: *frame,
            pixel: mapping.to_pixel(filled.position),
            row: row(last, *frame, time_of(*frame), filled),
        };
        let points: Vec<Estimate> = frames.iter().zip(&filling.points).map(point).collect();
        if points.len() != frames.len() || !points.iter().all(|p| p.pixel.is_finite()) {
            return Err(NOT_PLACED.into());
        }
        Ok(Estimates {
            points,
            warning: note.unwrap_or_else(|| NOT_MEASURED.into()),
            is_doubtful,
        })
    }

    /// As [`Self::value`]. None for a speed or an acceleration.
    pub fn estimated(&self, estimate: &Estimate, quantity: Quantity) -> Option<Measured> {
        self.value(&estimate.row, quantity)
    }

    /// The last point before a gap, and the points to judge the motion by. They must
    /// share the error of one click, with no bounce among them, and none of them may be
    /// waiting to be checked: one wrong place would carry the estimates off with it.
    fn beside(&self, gap: &Gap) -> Result<(&Row, Vec<Sample>), String> {
        let end = self.rows.partition_point(|row| row.frame <= gap.after);
        let (before, after) = self.rows.split_at(end);
        let (Some(last), Some(next)) = (before.last(), after.first()) else {
            return Err(NOT_PLACED.into());
        };
        if last.run.is_none() || last.run != next.run {
            return Err(TWO_CLICKS.into());
        }
        if self.is_split(last.frame, next.frame) {
            return Err(BOUNCED.into());
        }
        let is_alike = |row: &&Row| {
            let (low, high) = (row.frame.min(last.frame), row.frame.max(last.frame));
            row.run == last.run && !self.is_split(low, high)
        };
        let mut near: Vec<&Row> = before.iter().rev().filter(is_alike).take(SIDE).collect();
        near.reverse();
        near.extend(after.iter().filter(is_alike).take(SIDE));
        if let Some(why) = unchecked(&near) {
            return Err(why);
        }
        Ok((last, near.into_iter().map(Row::sample).collect()))
    }
}

/// Following often goes wrong just before it loses the object, which is where gaps are.
fn unchecked(rows: &[&Row]) -> Option<String> {
    let mut frames = rows.iter().filter(|row| row.to_check).map(|row| row.frame);
    let first = frames.next()?;
    Some(match frames.next_back() {
        None => format!(
            "The place in frame {first} may be wrong, and nobody has checked it. Check it before \
             you estimate this gap."
        ),
        Some(last) => format!(
            "Some places from frame {first} to {last} may be wrong, and nobody has checked them. \
             Check them before you estimate this gap."
        ),
    })
}

impl Row {
    /// As it was measured.
    pub(super) fn sample(&self) -> Sample {
        let Vector { x, y } = self.state.position;
        Sample {
            time: self.state.time,
            position: Point::new(x.value, y.value),
            cov: Cov2 {
                xx: x.sigma * x.sigma,
                xy: 0.0,
                yy: y.sigma * y.sigma,
            },
        }
    }
}

/// The error of the click is the same all along a run, so it comes from the last
/// point before the gap.
fn row(last: &Row, frame: usize, video_time: f64, filled: &Filled) -> Row {
    Row {
        frame,
        video_time,
        state: State {
            time: filled.time,
            position: Vector {
                x: Measured::new(filled.position.x, filled.cov.sigma_x()),
                y: Measured::new(filled.position.y, filled.cov.sigma_y()),
            },
            velocity: None,
            acceleration: None,
        },
        ..*last
    }
}
