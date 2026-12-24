//! A tape measure and a protractor.

use super::{CLEAR, MeasureError, Place, Reading, Ruler, in_world, wrapped};
use crate::calibration::Mapping;
use crate::geom::{Cov2, Point};

/// The line from one place to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tape {
    pub length: Reading,
    /// Direction of the line, from the x axis as placed. None when the ends are
    /// too close together to have one.
    pub angle: Option<Reading>,
}

impl Ruler {
    pub fn tape(&self, from: Place, to: Place) -> Result<Tape, MeasureError> {
        let arm = Arm::new(&self.mapping, from, to)?;
        let line = |m: &Mapping| -> Result<[f64; 2], MeasureError> {
            let along = m.to_world(to.pixel) - m.to_world(from.pixel);
            Ok([along.length(), wrapped(heading(along) - arm.heading)])
        };
        let scale = self.scale_covariance(line)?;
        let length = Reading {
            value: arm.length,
            placing: arm.length_sigma(),
            scale: scale[(0, 0)].sqrt(),
        };
        let angle = arm.is_clear().then(|| Reading {
            value: arm.heading,
            placing: arm.across.sqrt() / arm.length,
            scale: scale[(1, 1)].sqrt(),
        });
        Ok(Tape { length, angle })
    }

    /// The turn from the arm through `from` to the arm through `to`, about
    /// `corner`. Anticlockwise is positive, up to half a turn either way.
    pub fn protractor(
        &self,
        corner: Place,
        from: Place,
        to: Place,
    ) -> Result<Reading, MeasureError> {
        let first = Arm::new(&self.mapping, corner, from)?;
        let second = Arm::new(&self.mapping, corner, to)?;
        if !(first.is_clear() && second.is_clear()) {
            return Err(MeasureError::TooClose);
        }
        let value = wrapped(second.heading - first.heading);
        // Moving an arm's end sideways turns that arm. Moving the corner turns
        // both, by the opposite amounts.
        let (turn_from, turn_to) = (first.sideways() * -1.0, second.sideways());
        let turn_corner = (turn_from + turn_to) * -1.0;
        let (_, corner_cov) = in_world(&self.mapping, corner)?;
        let variance = along(first.end_cov, turn_from)
            + along(second.end_cov, turn_to)
            + along(corner_cov, turn_corner);
        let scale = self.scale_covariance(|m| {
            let at = |p: Place| m.to_world(p.pixel);
            let turn = heading(at(to) - at(corner)) - heading(at(from) - at(corner));
            Ok([wrapped(turn - value)])
        })?;
        Ok(Reading {
            value,
            placing: variance.max(0.0).sqrt(),
            scale: scale[(0, 0)].sqrt(),
        })
    }
}

/// A line between two places, in world units.
struct Arm {
    length: f64,
    heading: f64,
    end_cov: Cov2,
    /// Variance of one end from the other, along the line and across it.
    lengthwise: f64,
    across: f64,
    /// Largest standard uncertainty of one end from the other.
    blur: f64,
}

impl Arm {
    fn new(mapping: &Mapping, from: Place, to: Place) -> Result<Self, MeasureError> {
        let ((a, a_cov), (b, b_cov)) = (in_world(mapping, from)?, in_world(mapping, to)?);
        let line = b - a;
        let (heading, cov) = (heading(line), a_cov + b_cov);
        Ok(Self {
            length: line.length(),
            heading,
            end_cov: b_cov,
            lengthwise: along(cov, unit(heading)),
            across: along(cov, unit(heading).rotated(std::f64::consts::FRAC_PI_2)),
            blur: cov.sigma_max(),
        })
    }

    fn is_clear(&self) -> bool {
        self.length > CLEAR * self.blur
    }

    /// Ends that nearly touch can miss each other in any direction, not only
    /// along the line, and 95 % of such misses lie within 2.45 standard
    /// uncertainties rather than 1.96 (Rayleigh's distribution).
    fn length_sigma(&self) -> f64 {
        if self.is_clear() {
            self.lengthwise.sqrt()
        } else {
            self.blur * 2.448 / 1.96
        }
    }

    /// How the heading changes as the far end moves.
    fn sideways(&self) -> Point {
        unit(self.heading).rotated(std::f64::consts::FRAC_PI_2) * (1.0 / self.length)
    }
}

fn heading(p: Point) -> f64 {
    p.y.atan2(p.x)
}

fn unit(heading: f64) -> Point {
    Point::new(heading.cos(), heading.sin())
}

/// Variance of a point's component along `d`, times the square of its length.
fn along(cov: Cov2, d: Point) -> f64 {
    cov.through([[d.x, d.y], [0.0, 0.0]]).xx.max(0.0)
}
