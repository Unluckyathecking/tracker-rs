//! The tape measure: how far it is from one place to another.

mod model;

use super::angle;
use super::ends;
use super::graph;
use super::hold::Hold;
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
    /// One end of a tape and the frame it was put down in, while the other is being
    /// chosen.
    first: Option<(usize, Point)>,
    /// A tape that is still being dragged out.
    draft: Option<(Point, Point)>,
    hold: Hold,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl TapeMeasure {
    fn add(&mut self, session: &mut Session, places: [(usize, Point); 2]) {
        let mut ends = self.hold.put(session, &places).into_iter();
        if let (Some(from), Some(to)) = (ends.next(), ends.next()) {
            self.problem = model::add(session, from, to).err();
        }
    }

    /// Both ends of a tape can be moved, and so can all of it.
    fn handles(&mut self, canvas: &Canvas<'_>, session: &mut Session, tape: &Tape) {
        let name = tape.name();
        let (from, to) = (&tape.from, &tape.to);
        let hold = &mut self.hold;
        let first = hold.end(canvas, session, &format!("{name}, first end"), from, &[to]);
        let second = hold.end(canvas, session, &format!("{name}, second end"), to, &[from]);
        let line = [from.at, to.at];
        let all = hold.whole(
            canvas,
            session,
            &format!("All of {name}"),
            line,
            &[from, to],
        );
        let mut whole = all.to.unwrap_or_default().into_iter();
        let moved = Tape {
            number: tape.number,
            from: first.to.or(whole.next()).unwrap_or_else(|| from.clone()),
            to: second.to.or(whole.next()).unwrap_or_else(|| to.clone()),
        };
        if moved != *tape {
            self.problem = Tapes::change(session, moved).err();
        }
        if first.is_let_go || second.is_let_go || all.is_let_go {
            session.settle();
        }
    }

    fn one(&mut self, ui: &mut Ui, session: &mut Session, tape: &Tape) {
        let (name, frame) = (tape.name(), session.frame());
        ui.label(RichText::new(&name).strong());
        match model::measured(session, tape, frame) {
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
        if let Some(along) = ends::about(tape.ends()) {
            ui.label(along);
            graph::draw_button(ui, session, &name);
            if ui.button(format!("Let go of {name}")).clicked() {
                let fixed = Tape {
                    number: tape.number,
                    from: tape.from.let_go(session, frame),
                    to: tape.to.let_go(session, frame),
                };
                self.problem = Tapes::change(session, fixed).err();
                session.settle();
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
            Some(_) => "Click the other end. It sticks to the middle of a tracked object.".into(),
            None => "Drag from one end to the other, or click each end.".into(),
        }
    }

    fn takes_touches(&self) -> bool {
        true
    }

    fn touch(&mut self, session: &mut Session, touch: Touch) {
        match touch {
            Touch::Click { frame, at } => match self.first.take() {
                None => self.first = Some((frame, at)),
                Some(from) => self.add(session, [from, (frame, at)]),
            },
            Touch::Drag { from, to, .. } => {
                self.first = None;
                self.draft = Some((from, to));
            }
            Touch::Drop { frame, from, to } => {
                self.draft = None;
                self.add(session, [(frame, from), (frame, to)]);
            }
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        self.hold.look(canvas);
        let tapes = Tapes::of(session).unwrap_or_default();
        for tape in tapes.all {
            // Nothing is drawn where nobody knows it is. The panel says why.
            if let Some(frame) = canvas.frame
                && let Ok(from) = tape.from.place(session, frame)
                && let Ok(to) = tape.to.place(session, frame)
            {
                canvas.line(from.pixel, to.pixel);
                let middle = (from.pixel + to.pixel) * 0.5;
                let reading = model::reading(session, &tape, frame);
                canvas.label(middle, &format!("{}: {reading}", tape.name()));
            }
            // A handle would take the click that chooses the other end.
            if self.first.is_none() {
                self.handles(canvas, session, &tape);
            }
        }
        if let Some((from, to)) = self.draft.or(self.first.map(|(_, at)| at).zip(canvas.aim)) {
            canvas.line(from, to);
        }
        self.hold.aim(canvas, session);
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
        if model::has_turned(session) {
            ui.label(angle::TURNS);
        }
    }

    fn columns(&self, session: &Session) -> Vec<Column> {
        model::columns(session)
    }
}
