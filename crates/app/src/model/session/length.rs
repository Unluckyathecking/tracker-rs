//! The known length.

use super::change::SET_LENGTH;
use super::{Session, Step};
use crate::model::Unit;
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;

/// One end of the line along something of known length, or of the fitted part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    First,
    Second,
}

/// Shorter lines are slips of the hand, in pixels of the video.
const SHORTEST: f64 = 3.0;

/// The same scale in another unit, unless its numbers could not be saved.
fn told_in(scale: Scale, from: Unit, into: Unit) -> Option<Scale> {
    let turn = |length| from.turn(length, into);
    Some(match scale {
        Scale::Line { a, b, length } => Scale::Line {
            a,
            b,
            length: turn(length)?,
        },
        Scale::Rectangle {
            corners,
            width,
            height,
        } => Scale::Rectangle {
            corners,
            width: turn(width)?,
            height: turn(height)?,
        },
    })
}

impl Session {
    /// The line as it should be drawn: the one just drawn, or the one in use.
    pub fn line(&self) -> Option<(Point, Point)> {
        self.draft.or(match self.project().calibration.scale {
            Some(Scale::Line { a, b, .. }) => Some((a, b)),
            _ => None,
        })
    }

    /// Whether a line has been drawn that has no length yet.
    pub fn is_drafting(&self) -> bool {
        self.draft.is_some()
    }

    /// Draw a new line. The scale in use stays until a length is given.
    pub fn draw_line(&mut self, a: Point, b: Point) {
        self.draft = Some((self.inside(a), self.inside(b)));
    }

    /// The new line is finished. Too short a one was a slip.
    pub fn finish_line(&mut self) {
        if self.draft.is_some_and(|(a, b)| a.distance(b) < SHORTEST) {
            self.draft = None;
        }
    }

    pub fn move_end(&mut self, end: End, to: Point) {
        let to = self.inside(to);
        let place = |a: &mut Point, b: &mut Point| match end {
            End::First => *a = to,
            End::Second => *b = to,
        };
        if let Some((a, b)) = &mut self.draft {
            place(a, b);
        } else {
            self.adjust("ends of the line", |p| {
                let Some(Scale::Line { a, b, length }) = p.calibration.scale else {
                    return;
                };
                let (mut a, mut b) = (a, b);
                place(&mut a, &mut b);
                if a.distance(b) >= SHORTEST {
                    p.calibration.scale = Some(Scale::Line { a, b, length });
                    // They are no longer evenly spaced between the ends.
                    p.calibration.marks_between.clear();
                }
            });
        }
    }

    /// The typed length and its unit, or what to type instead.
    pub fn typed_length(&self) -> Result<(f64, Unit), String> {
        self.length_unit.read(&self.length_text)
    }

    /// Use the typed length for the line, and go on to the next step. Everything is
    /// measured in the unit it was typed in.
    pub fn set_length(&mut self) {
        let (Some((a, b)), Ok((length, unit))) = (self.line(), self.typed_length()) else {
            return;
        };
        let was_tilted = self.has_rectangle();
        let is_new = self.draft.is_some();
        self.edit(SET_LENGTH, |p| {
            if was_tilted {
                // It counted from the bottom of the rectangle.
                p.calibration.angle = 0.0;
            }
            if is_new {
                p.calibration.marks_between.clear();
            }
            p.calibration.scale = Some(Scale::Line { a, b, length });
            p.calibration.unit = unit.symbol().into();
        });
        self.draft = None;
        self.prefill_length();
        self.leave_length();
    }

    /// The unit that everything is measured in, if it is one of those on offer.
    pub fn unit(&self) -> Option<Unit> {
        let calibration = &self.project().calibration;
        calibration.scale?;
        Unit::from_symbol(&calibration.unit)
    }

    /// Measure everything in another unit. Nothing gets longer or shorter by it.
    pub fn change_unit(&mut self, into: Unit) {
        let Some(from) = self.unit().filter(|_| self.is_settled()) else {
            return;
        };
        let scale = self.project().calibration.scale;
        let Some(scale) = scale.and_then(|scale| told_in(scale, from, into)) else {
            return;
        };
        if from != into {
            self.edit("unit of length", |p| {
                p.calibration.scale = Some(scale);
                p.calibration.unit = into.symbol().into();
            });
            self.prefill_length();
        }
    }

    /// Go on without one, in pixels.
    pub fn skip_length(&mut self) {
        self.draft = None;
        self.leave_length();
    }

    pub(super) fn leave_length(&mut self) {
        self.step = if self.is_done(Step::Object) {
            Step::Graph
        } else {
            Step::Object
        };
    }

    pub(super) fn prefill_length(&mut self) {
        let calibration = &self.project().calibration;
        let Some(Scale::Line { length, .. }) = calibration.scale else {
            return;
        };
        match Unit::from_symbol(&calibration.unit) {
            Some(unit) => {
                self.length_unit = unit;
                self.length_text = length.to_string();
            }
            // Without its unit, it would be taken for a length in the one on the menu.
            None => self.length_text = format!("{length} {}", calibration.unit),
        }
    }
}
