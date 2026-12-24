//! The tape measure: how far it is from one place to another.

mod model;

use super::angle;
use super::ends::End;
use super::hold;
use super::kept::Kept;
use super::{Canvas, Plugin, Touch};
use crate::model::{Session, told};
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
        let (from, to) = (End::fixed(session, from), End::fixed(session, to));
        self.problem = model::add(session, from, to).err();
    }

    /// Both ends of a tape can be moved, and so can all of it.
    fn handles(&mut self, canvas: &Canvas<'_>, session: &mut Session, tape: &Tape) {
        let name = tape.name();
        let (from, to) = (&tape.from, &tape.to);
        let first = hold::end(canvas, session, &format!("{name}, first end"), from);
        let second = hold::end(canvas, session, &format!("{name}, second end"), to);
        let line = [from.at, to.at];
        let all = hold::whole(
            canvas,
            session,
            &format!("All of {name}"),
            line,
            &[from, to],
        );
        let mut whole = all.to.unwrap_or_default().into_iter();
        let moved = Tape {
            number: tape.number,
            from: first.to.or(whole.next()).unwrap_or(*from),
            to: second.to.or(whole.next()).unwrap_or(*to),
        };
        if moved != *tape {
            self.problem = Tapes::change(session, moved).err();
        }
        if first.is_let_go || second.is_let_go || all.is_let_go {
            session.settle();
        }
    }

    fn one(&mut self, ui: &mut Ui, session: &mut Session, tape: &Tape) {
        let name = tape.name();
        ui.label(RichText::new(&name).strong());
        match model::measured(session, tape) {
            Ok(found) => {
                ui.label(told(found.length.measured(), model::unit(session)));
                if let Some(turn) = found.angle {
                    let shown = angle::show(ui, session, &name, turn.measured());
                    self.problem = shown.err().or(self.problem.take());
                }
            }
            Err(why) => {
                ui.label(why);
            }
        }
        if ui.button(format!("Delete {name}")).clicked() {
            self.problem = Tapes::delete(session, tape.number).err();
        }
        ui.add_space(8.0);
    }
}

impl Plugin for TapeMeasure {
    fn key(&self) -> &'static str {
        Tape::KEY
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
        Tapes::of(session).err()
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
            let (from, to) = (tape.from.at, tape.to.at);
            canvas.line(from, to);
            let reading = model::reading(session, &tape);
            canvas.label((from + to) * 0.5, &format!("{}: {reading}", tape.name()));
            // A handle would take the click that chooses the other end.
            if self.first.is_none() {
                self.handles(canvas, session, &tape);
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
        for tape in &tapes.all {
            self.one(ui, session, tape);
        }
        ui.label(model::about_uncertainty(session));
        ui.label("Angles are from the x axis, anticlockwise.");
    }

    fn columns(&self, session: &Session) -> Vec<Column> {
        model::columns(session)
    }
}
