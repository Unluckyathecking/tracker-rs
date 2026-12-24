//! How certain the mark is that places are measured from.

use super::{Row, place_error};
use crate::calibration::Mapping;
use crate::geom::Measured;
use crate::kinematics::Vector;
use crate::project::{Project, TrackedObject};

/// The errors that every place has from its zero. None at all if the user chose the
/// zero, as that is a point and no measurement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct ZeroError {
    /// The row that is the zero itself, whose place is exact.
    pub frame: Option<usize>,
    /// The error of that mark alone.
    pub scatter: Vector,
    /// The error of the click that it was followed from, and the run of this object
    /// that shares it.
    click: Vector,
    run: Option<u32>,
}

impl ZeroError {
    pub fn new(project: &Project, object: &TrackedObject, mapping: &Mapping, rows: &[Row]) -> Self {
        let first = project.first_mark();
        let Some((_, frame, mark)) = first.filter(|_| project.calibration.origin.is_none()) else {
            return Self::default();
        };
        let is_own = object.marks.get(&frame) == Some(mark);
        if let Some(row) = rows.iter().find(|row| is_own && row.frame == frame) {
            return Self {
                frame: Some(frame),
                scatter: row.state.position,
                click: row.click,
                run: row.run,
            };
        }
        // It was left out or belongs to another object. Its run may still say how good
        // the tracking was.
        let run = mark.run.filter(|_| is_own);
        let next = rows.iter().find(|row| run.is_some() && row.run == run);
        let alone = || place_error(mapping, mark.pixel, mark.cov);
        Self {
            frame: None,
            scatter: next.map_or_else(alone, |row| row.state.position),
            click: super::click_error(mapping, mark),
            run,
        }
    }

    /// The error of the clicks that a place and its zero were followed from. It is
    /// the same for a whole run, and cancels if both come from one click.
    pub fn clicks(&self, row: &Row) -> Vector {
        if row.run.is_some() && row.run == self.run {
            return Vector::default();
        }
        let both = |a: Measured, b: Measured| Measured::new(0.0, a.sigma.hypot(b.sigma));
        Vector {
            x: both(row.click.x, self.click.x),
            y: both(row.click.y, self.click.y),
        }
    }
}
