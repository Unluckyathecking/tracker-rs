//! Camera correction: a rectangle for a tilted camera, and a straight edge for a lens that
//! bends the picture. What they set belongs to the scale of the project, so this tool saves
//! nothing of its own.

mod edge;
mod grid;
mod rectangle;

use super::{Canvas, Plugin, Touch};
use crate::model::{Corrected, Session};
use crate::ui::say;
use edge::Edge;
use eframe::egui::{RichText, Ui};
use rectangle::Rectangle;
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::notation::written;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Part {
    #[default]
    Rectangle,
    Edge,
}

#[derive(Default)]
pub struct Camera {
    part: Part,
    rectangle: Rectangle,
    edge: Edge,
    /// Why the last change was not made.
    problem: Option<String>,
}

/// Where lengths come from now, so that nobody has to guess which of the ways counts.
fn in_use(session: &Session) -> String {
    let calibration = &session.project().calibration;
    let unit = &calibration.unit;
    let scale = written(&match calibration.scale {
        None => "No length is set yet, so lengths are in pixels.".to_owned(),
        Some(Scale::Line { length, .. }) if calibration.marks_between.is_empty() => {
            format!("Lengths come from your line of {length} {unit}.")
        }
        Some(Scale::Line { length, .. }) => {
            format!("Lengths come from your line of {length} {unit} and the marks along it.")
        }
        Some(Scale::Rectangle { width, height, .. }) => {
            format!("Lengths come from your rectangle of {width} by {height} {unit}.")
        }
    });
    let lens = if calibration.lens.bulge == 0.0 {
        ""
    } else {
        " The lens is corrected."
    };
    format!("In use now: {scale}{lens}")
}

/// Whether it could be used and is not yet. The tool can be left without using it, so it has
/// to be said.
fn is_waiting(session: &Session, found: Option<&Result<Corrected, String>>) -> bool {
    let found = found.and_then(|found| found.as_ref().ok());
    found.is_some_and(|found| {
        !found.is_straight && found.calibration != session.project().calibration
    })
}

/// `1.2 %`, without a precision that no estimate has.
fn percent(share: f64) -> String {
    match 100.0 * share {
        p if !p.is_finite() || p >= 100.0 => "more than 100 %".into(),
        p if p >= 10.0 => format!("{p:.0} %"),
        p if p >= 0.1 => written(&format!("{p:.1} %")),
        _ => "less than 0.1 %".into(),
    }
}

/// A place at the very edge of the screen's picture can be a hair outside.
fn on_picture(session: &Session, at: Point) -> Point {
    let (w, h) = (session.clip.width as f64, session.clip.height as f64);
    Point::new(at.x.clamp(0.0, w), at.y.clamp(0.0, h))
}

/// Points to drag, with an enlarged look at the one that is held. Returns whether any moved.
fn handles(canvas: &Canvas<'_>, session: &Session, points: &mut [Point], name: &str) -> bool {
    let (mut held, mut has_moved) = (None, false);
    for (k, point) in points.iter_mut().enumerate() {
        let grip = canvas.handle(&format!("{name} {}", k + 1), *point);
        if let Some(to) = grip.to {
            *point = on_picture(session, to);
            has_moved = true;
        }
        if grip.is_held {
            held = Some(*point);
        }
    }
    if let Some(at) = held {
        canvas.magnify(at);
    }
    has_moved
}

impl Plugin for Camera {
    fn key(&self) -> &'static str {
        "camera"
    }

    fn name(&self) -> &'static str {
        "Camera correction"
    }

    fn about(&self) -> &'static str {
        "Correct a tilted camera, or a lens that bends straight edges."
    }

    fn search(&self) -> &'static str {
        "perspective rectangle corners skew keystone slanted square-on bulge barrel bent fisheye \
         curved distortion wide action grid"
    }

    fn enter(&mut self, session: &mut Session) {
        if self.rectangle.is_kept(session) || self.edge.is_kept(session) {
            return;
        }
        self.rectangle = Rectangle::of(session);
        self.edge = Edge::of(session);
        let calibration = &session.project().calibration;
        if !calibration.edge.is_empty() && !calibration.has_rectangle() {
            self.part = Part::Edge;
        }
    }

    fn leave(&mut self, session: &mut Session) {
        // Four clicks and two numbers are too much to do again after "Done".
        let Self {
            part,
            rectangle,
            edge,
            ..
        } = std::mem::take(self);
        match part {
            Part::Rectangle if rectangle.is_kept(session) => self.rectangle = rectangle,
            Part::Edge if edge.is_kept(session) => (self.part, self.edge) = (part, edge),
            _ => {}
        }
    }

    fn hint(&self, session: &Session) -> String {
        match self.part {
            Part::Rectangle => self.rectangle.hint(session),
            Part::Edge => self.edge.hint(session),
        }
    }

    fn takes_touches(&self) -> bool {
        match self.part {
            Part::Rectangle => self.rectangle.takes_more(),
            Part::Edge => self.edge.takes_more(),
        }
    }

    fn touch(&mut self, session: &mut Session, touch: Touch) {
        let at = match touch {
            Touch::Click { at, .. } | Touch::Drop { to: at, .. } => on_picture(session, at),
            Touch::Drag { .. } => return,
        };
        self.problem = None;
        match self.part {
            Part::Rectangle => self.rectangle.add(at),
            Part::Edge => self.edge.add(at),
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        if !canvas.is_active {
            rectangle::paint_set(canvas, session);
            return;
        }
        let has_moved = match self.part {
            Part::Rectangle => self.rectangle.paint(canvas, session),
            Part::Edge => self.edge.paint(canvas, session),
        };
        if has_moved {
            self.problem = None;
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        ui.horizontal_wrapped(|ui| {
            for (part, name) in [
                (Part::Rectangle, "Tilted camera"),
                (Part::Edge, "Bent edges"),
            ] {
                if ui.radio_value(&mut self.part, part, name).clicked() {
                    self.problem = None;
                }
            }
        });
        if let Some(why) = &self.problem {
            say(ui, why, true);
        }
        let done = match self.part {
            Part::Rectangle => self.rectangle.panel(ui, session),
            Part::Edge => self.edge.panel(ui, session),
        };
        if let Some(done) = done {
            self.problem = done.err();
        }
        ui.add_space(4.0);
        ui.label(RichText::new(in_use(session)).size(13.0));
    }
}

#[cfg(test)]
mod tests;
