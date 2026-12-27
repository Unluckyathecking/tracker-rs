//! What something of known shape can settle: where the axes count from, and the scale.

use super::camera::WAIT;
use super::change::SET_LENGTH;
use super::{Session, Step, line};
use crate::model::Unit;
use tracker_core::analysis::Distance;
use tracker_core::calibration::{Calibration, Scale};
use tracker_core::geom::Point;

/// A project can be saved with a zero up to 10 pictures outside the picture.
const FURTHEST: f64 = 9.0;

impl Session {
    /// Why the axes cannot count from this place. It may be outside the picture, unlike one
    /// that is dragged there.
    pub fn can_place_zero(&self, at: Point) -> Result<(), String> {
        let near = |at: f64, side: usize| {
            let side = side as f64;
            (-FURTHEST * side..=(1.0 + FURTHEST) * side).contains(&at)
        };
        if !near(at.x, self.clip.width) || !near(at.y, self.clip.height) {
            return Err("This place is too far outside the picture to count from.".into());
        }
        let trial = self.bare(&self.project().calibration, at);
        trial.mapping().map(drop).map_err(|why| why.to_string())
    }

    /// Count from this place, as one step to undo.
    pub fn place_zero(&mut self, at: Point) -> Result<(), String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        self.can_place_zero(at)?;
        self.settle();
        self.edit("zero point", |p| p.calibration.origin = Some(at));
        Ok(())
    }

    /// Measure everything by this scale, as one step to undo. What was said about the line
    /// before does not go for a new one.
    pub fn set_scale(&mut self, scale: Scale, unit: Unit) -> Result<(), String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        let calibration = Calibration {
            scale: Some(scale),
            unit: unit.symbol().into(),
            ..self.project().calibration.clone()
        };
        let trial = self.bare(&calibration, self.project().zero().place);
        trial.mapping().map_err(|why| why.to_string())?;
        self.settle();
        self.edit(SET_LENGTH, |p| {
            p.calibration = calibration;
            if matches!(scale, Scale::Line { .. }) {
                line::keep(p, Distance::default());
            }
        });
        self.draft = None;
        self.prefill_length();
        if self.step == Step::Length {
            self.leave_length();
        }
        Ok(())
    }
}
