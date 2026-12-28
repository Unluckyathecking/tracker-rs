//! The known length.

use super::change::SET_LENGTH;
use super::{Session, Step, line};
use crate::model::Unit;
use crate::model::length::without_unit;
use tracker_core::analysis::Distance;
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::notation::written;

/// One end of the line along something of known length, or of the fitted part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    First,
    Second,
}

/// Shorter lines are slips of the hand, in pixels of the video.
const SHORTEST: f64 = 3.0;

const ENDS: &str = "ends of the line";

/// The same scale in another unit, unless its numbers could not be saved.
pub(super) fn told_in(scale: Scale, from: Unit, into: Unit) -> Option<Scale> {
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

/// What there was when another line was begun, to go back to if it comes to nothing.
#[derive(Clone, Copy, Debug)]
pub struct LineBefore {
    draft: Option<(Point, Point)>,
    drawn_in: usize,
    waits: bool,
    asked: Distance,
}

impl LineBefore {
    /// Whether a line was waiting for its length.
    pub fn waits(&self) -> bool {
        self.draft.is_some()
    }
}

impl Session {
    /// To remember before another line is begun.
    pub fn line_before(&self) -> LineBefore {
        LineBefore {
            draft: self.draft,
            drawn_in: self.draft_in,
            waits: self.draft_waits,
            asked: self.asked,
        }
    }

    /// Let go of a line that was only begun. The one from before waits for its length
    /// again, or the one in use stays, or there is none.
    pub fn go_back_to(&mut self, before: LineBefore) {
        self.draft = before.draft;
        self.draft_in = before.drawn_in;
        self.draft_waits = before.waits;
        self.asked = before.asked;
    }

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
        self.asked = Distance::default();
        self.draft_waits &= self.is_drafting();
        self.draft = Some((self.inside(a), self.inside(b)));
        self.draft_in = self.frame;
        self.drew_own_line();
    }

    /// The new line is finished. Too short a one was a slip.
    pub fn finish_line(&mut self) {
        let is_slip = self.draft.is_some_and(|(a, b)| a.distance(b) < SHORTEST);
        if !is_slip {
            self.draft_waits = self.is_drafting();
        } else if self.draft_waits {
            self.drop_line();
        } else {
            // What is in the box was typed for the line in use.
            self.draft = None;
        }
    }

    /// Let go of a line that has no length yet. What is in the box may have been typed for
    /// it, so the box goes back to the length of the line in use.
    pub(super) fn drop_line(&mut self) {
        if self.draft.take().is_some() {
            self.prefill_length();
        }
    }

    /// Move one end, which changes the scale.
    pub fn move_end(&mut self, end: End, to: Point) {
        let to = self.inside(to);
        match (self.line(), end) {
            (Some((_, b)), End::First) => self.put_line(ENDS, to, b, Point::default()),
            (Some((a, _)), End::Second) => self.put_line(ENDS, a, to, Point::default()),
            (None, _) => {}
        }
    }

    /// Move the whole line by so much, with any marks along it. That leaves the scale as
    /// it is where [`Session::is_scale_even`].
    pub fn move_line(&mut self, by: Point) {
        let Some((a, b)) = self.line() else {
            return;
        };
        // Held back as a whole, or it would get shorter at the edge of the picture. One
        // from a file can be outside already.
        let held = |by: f64, a: f64, b: f64, size: usize| {
            let (low, high) = (a.min(b), size as f64 - a.max(b));
            by.clamp(-low.max(0.0), high.max(0.0))
        };
        let by = Point::new(
            held(by.x, a.x, b.x, self.clip.width),
            held(by.y, a.y, b.y, self.clip.height),
        );
        if by != Point::default() {
            self.put_line("moving the line", a + by, b + by, by);
        }
    }

    /// Whether a line would be as long anywhere in the picture. A correction of the lens,
    /// or marks along a ruler, which only other programs set, make a difference.
    pub fn is_scale_even(&self) -> bool {
        let calibration = &self.project().calibration;
        calibration.lens.bulge == 0.0 && calibration.marks_between.is_empty()
    }

    /// Whether setting a length for the line just drawn takes marks along the old one away.
    pub fn drops_marks(&self) -> bool {
        self.is_drafting() && !self.project().calibration.marks_between.is_empty()
    }

    /// Whether setting a length for the line just drawn takes a rectangle away, which corrects
    /// a tilted camera.
    pub fn drops_rectangle(&self) -> bool {
        self.is_drafting() && self.project().calibration.has_rectangle()
    }

    /// Both during a drag, which moves the marks between the ends `by` so much. Call
    /// [`Session::settle`] after it.
    fn put_line(&mut self, label: &'static str, a: Point, b: Point, by: Point) {
        if self.draft.is_some() {
            self.draft = Some((a, b));
        } else if let Some(Scale::Line { length, .. }) = self.project().calibration.scale
            && a.distance(b) >= SHORTEST
        {
            self.adjust(label, |p| {
                p.calibration.scale = Some(Scale::Line { a, b, length });
                for mark in &mut p.calibration.marks_between {
                    *mark = *mark + by;
                }
            });
        }
    }

    /// The typed length and its unit, or what to type instead.
    pub fn typed_length(&self) -> Result<(f64, Unit), String> {
        self.length_unit.read(&self.length_text)
    }

    /// The user has changed the text of the length, which was `before`. A unit that was
    /// typed is then the one for the next number too.
    pub fn retyped(&mut self, before: &str) {
        let now = self.length_text.as_str();
        // Deleting " mm" letter by letter passes through "m", which nobody typed.
        if before.starts_with(now) && without_unit(before) == without_unit(now) {
            return;
        }
        for text in [before, now] {
            if let Some(unit) = Unit::typed(text) {
                self.length_unit = unit;
            }
        }
    }

    /// The line's length and the typed one, if they differ in the unit alone. That makes
    /// everything longer or shorter, and may be meant as another unit for the results.
    pub fn same_number(&self) -> Option<(String, String)> {
        let Some(Scale::Line { length, .. }) = self.project().calibration.scale else {
            return None;
        };
        let (typed, unit) = self.typed_length().ok()?;
        let before = self.unit().filter(|before| *before != unit)?;
        let told = |unit: Unit| format!("{length} {}", unit.symbol());
        (typed == length && !self.is_drafting()).then(|| (told(before), told(unit)))
    }

    /// Choose the unit of the typed length, instead of one typed after the number.
    pub fn choose_unit(&mut self, unit: Unit) {
        if Unit::typed(&self.length_text).is_some() {
            self.length_text = without_unit(&self.length_text).into();
        }
        self.length_unit = unit;
    }

    /// Use the typed length for the line, and go on to the next step. Everything is
    /// measured in the unit it was typed in.
    pub fn set_length(&mut self) {
        let (Some((a, b)), Ok((length, unit))) = (self.line(), self.typed_length()) else {
            return;
        };
        let asked = self.draft.map(|_| self.asked);
        self.edit(SET_LENGTH, |p| {
            if p.calibration.has_rectangle() {
                // It counted from the bottom of the rectangle.
                p.calibration.angle = 0.0;
            }
            p.calibration.scale = Some(Scale::Line { a, b, length });
            p.calibration.unit = unit.symbol().into();
            if let Some(asked) = asked {
                line::keep(p, asked);
                // They were along the line before.
                p.calibration.marks_between.clear();
            }
        });
        self.draft = None;
        self.prefill_length();
        self.leave_length();
    }

    /// Whether a click on the video takes the typed length and is about the object too. Only
    /// for the first line, before there is an object: later the box may hold an old number.
    pub fn takes_length_by_click(&self) -> bool {
        self.is_drafting() && !self.is_done(Step::Length) && !self.is_done(Step::Object)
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
        self.carried = None;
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
                self.length_text = written(&length.to_string());
            }
            // Without its unit, it would be taken for a length in the one on the menu.
            None => self.length_text = written(&format!("{length} {}", calibration.unit)),
        }
    }
}
