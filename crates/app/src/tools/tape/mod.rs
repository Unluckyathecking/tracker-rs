//! The tape measure: how far it is from one place to another.

mod model;

use super::{Canvas, Plugin, Touch};
use crate::model::Session;
use crate::ui::is_meant;
use crate::ui::theme::palette;
use eframe::egui::{RichText, Ui};
use model::{Tape, Tapes};
use tracker_core::geom::Point;
use tracker_core::table::Column;

#[derive(Default)]
pub struct TapeMeasure {
    /// One end of a tape, while the other is being chosen.
    first: Option<Point>,
    /// A tape that is still being dragged out.
    draft: Option<(Point, Point)>,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl TapeMeasure {
    fn add(&mut self, session: &mut Session, from: Point, to: Point) {
        self.problem = Tapes::add(session, from, to).err();
    }

    /// Both ends of a tape can be moved.
    fn ends(&mut self, canvas: &Canvas<'_>, session: &mut Session, tape: Tape) {
        let name = tape.name();
        let first = canvas.handle(&format!("{name}, first end"), tape.from);
        let second = canvas.handle(&format!("{name}, second end"), tape.to);
        if first.to.or(second.to).is_some() {
            let moved = Tape {
                from: first.to.unwrap_or(tape.from),
                to: second.to.unwrap_or(tape.to),
                ..tape
            };
            self.problem = Tapes::change(session, moved).err();
        }
        if first.is_let_go || second.is_let_go {
            session.settle();
        }
    }
}

impl Plugin for TapeMeasure {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Tape measure"
    }

    fn about(&self) -> &'static str {
        "Measure how far it is from one place to another."
    }

    fn search(&self) -> &'static str {
        "ruler length distance size height width"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        session
            .needs_still_camera()
            .or_else(|| Tapes::of(session).err())
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn hint(&self, _session: &Session) -> String {
        match self.first {
            Some(_) => "Click the other end.".into(),
            None => "Drag from one end to the other, or click each end.".into(),
        }
    }

    fn takes_touches(&self) -> bool {
        true
    }

    fn touch(&mut self, session: &mut Session, touch: Touch) {
        match touch {
            Touch::Click { at, .. } => match self.first.take() {
                None => self.first = Some(at),
                Some(from) => self.add(session, from, at),
            },
            Touch::Drag { from, to, .. } => {
                self.first = None;
                self.draft = Some((from, to));
            }
            Touch::Drop { from, to, .. } => {
                self.draft = None;
                self.add(session, from, to);
            }
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let tapes = Tapes::of(session).unwrap_or_default();
        for tape in tapes.all {
            canvas.line(tape.from, tape.to);
            let middle = (tape.from + tape.to) * 0.5;
            let text = format!("{}: {}", tape.name(), model::reading(session, &tape));
            canvas.label(middle, &text);
            // A handle would take the click that chooses the other end.
            if self.first.is_none() {
                self.ends(canvas, session, tape);
            }
        }
        if let Some((from, to)) = self.draft.or(self.first.zip(canvas.aim)) {
            canvas.line(from, to);
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        let tapes = Tapes::of(session).unwrap_or_default();
        if tapes.all.is_empty() {
            ui.label("There are no tapes yet.");
            return;
        }
        // Above the tapes, or many of them would push it out of sight.
        if let Some(doubt) = session.project().distance_doubt() {
            let told = format!("{doubt} {}", model::AS_FAR);
            ui.label(RichText::new(told).color(palette(ui).on_alert));
            ui.add_space(8.0);
        }
        for tape in tapes.all {
            let name = tape.name();
            ui.label(RichText::new(&name).strong());
            ui.label(model::reading(session, &tape));
            if is_meant(&ui.button(format!("Delete {name}"))) {
                self.problem = Tapes::delete(session, tape.number).err();
            }
            ui.add_space(8.0);
        }
        ui.label(model::about_uncertainty(session));
    }

    fn columns(&self, session: &Session) -> Vec<Column> {
        model::columns(session)
    }
}
