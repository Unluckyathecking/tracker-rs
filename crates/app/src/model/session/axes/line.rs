//! Turning the axes to fit a line in the picture.

use super::super::Session;
use super::turned;
use std::f64::consts::{FRAC_PI_2, PI};
use tracker_core::calibration::Scale;
use tracker_core::geom::{Measured, Point};
use tracker_core::measure::{MeasureError, Place, Ruler};

/// What a line in the picture is said to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meaning {
    /// Really level, as a table or a spirit level is.
    Level,
    /// Really upright, as a plumb line is.
    Upright,
    /// The way that x goes, from the first end to the second.
    AlongX,
}

impl Session {
    /// The angle of a line, from its first end to its second and measured as the angle
    /// of the axes is.
    pub fn line_angle(&self, from: Point, to: Point) -> Result<Measured, String> {
        let ruler = Ruler::new(self.project()).map_err(|why| why.to_string())?;
        let tape = ruler.tape(Place::click(from), Place::click(to));
        let angle = tape.map(|tape| tape.angle).map_err(|why| why.to_string())?;
        let angle = angle.ok_or_else(|| MeasureError::TooClose.to_string())?;
        let Measured { value, sigma } = angle.measured();
        let value = turned(self.project().calibration.angle + value);
        Ok(Measured::new(value, sigma))
    }

    /// Turn the axes so that a line is what it is said to be.
    pub fn turn_axes_by_line(
        &mut self,
        from: Point,
        to: Point,
        meaning: Meaning,
    ) -> Result<(), String> {
        let line = self.line_angle(from, to)?.value;
        self.set_axes_angle(match meaning {
            Meaning::Level => rightwards(line),
            Meaning::Upright => rightwards(line - FRAC_PI_2),
            Meaning::AlongX => line,
        })
    }

    pub(super) fn known_line_angle(&self) -> Option<Measured> {
        match self.project().calibration.scale {
            Some(Scale::Line { a, b, .. }) => self.line_angle(a, b).ok(),
            _ => None,
        }
    }

    /// How far the line of known length is from the nearer axis, with the name of that
    /// axis, if it is so little that it may have been meant to lie along it. Nothing if
    /// it is too little to tell.
    pub fn known_line_off(&self) -> Option<(Measured, &'static str)> {
        const LITTLE: f64 = 5.0 * PI / 180.0;
        let line = self.known_line_angle()?;
        let from_x = rightwards(line.value - self.project().calibration.angle);
        let from_y = rightwards(from_x - FRAC_PI_2);
        let (off, axis) = if from_x.abs() < from_y.abs() {
            (from_x, "x")
        } else {
            (from_y, "y")
        };
        let is_clear = off.abs() > 1.96 * line.sigma;
        (is_clear && off.abs() < LITTLE).then_some((Measured::new(off, line.sigma), axis))
    }

    /// Turn the axes by the little that [`Self::known_line_off`] gives.
    pub fn match_known_line(&mut self) -> Result<(), String> {
        let angle = self.project().calibration.angle;
        let off = self.known_line_off().map_or(0.0, |(off, _)| off.value);
        self.set_axes_angle(angle + off)
    }
}

/// The same line, taken the way that is within a quarter turn of level.
fn rightwards(angle: f64) -> f64 {
    angle - PI * (angle / PI).round() + 0.0
}
