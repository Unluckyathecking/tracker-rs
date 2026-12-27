//! How certain the mark is that places are measured from.

use super::{Row, place_error, runs};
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
    pub run: Option<u32>,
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
                scatter: row.whole_place(),
                click: row.click,
                run: row.run,
            };
        }
        // It was left out or belongs to another object. If it is this object's, the marks
        // that were made the same way say how good it is.
        //
        // If its run has only one other mark in use, that one holds the error of their
        // click as its own, so the click counts twice. This is rare, and errs on the wide
        // side.
        let run = mark.run.filter(|_| is_own);
        let is_alike = |row: &&Row| match run {
            Some(_) => row.run == run,
            None => is_own && mark.run.is_none() && row.by_hand,
        };
        let next = rows.iter().find(is_alike);
        let own = runs::own_error(mark, mapping.click_error());
        let alone = || place_error(mapping, mark.pixel, own);
        Self {
            frame: None,
            scatter: next.map_or_else(alone, |row| row.whole_place()),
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

    /// The error of its own click and that of its zero's, unless they are the same.
    pub fn separate_clicks(&self, row: &Row) -> [Vector; 2] {
        match row.run.is_some() && row.run == self.run {
            true => [Vector::default(); 2],
            false => [row.click, self.click],
        }
    }
}
