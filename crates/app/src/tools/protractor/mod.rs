//! The protractor: the angle between two arms, or between an arm and straight down.

mod arc;
mod model;

use super::angle::{self, AngleUnit};
use super::ends::End;
use super::hold;
use super::kept::Kept;
use super::{Canvas, Plugin, Touch};
use crate::model::Session;
use crate::ui::theme::palette;
use eframe::egui::{RichText, Ui};
use model::{Angle, Angles};
use tracker_core::geom::Point;
use tracker_core::table::Column;

#[derive(Default)]
pub struct Protractor {
    /// Whether the next angle is counted from straight down.
    from_down: bool,
    /// The places clicked for it so far.
    places: Vec<Point>,
    /// An arm that is still being dragged out.
    draft: Option<(Point, Point)>,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl Protractor {
    fn needed(&self) -> usize {
        if self.from_down { 2 } else { 3 }
    }

    fn put(&mut self, session: &mut Session, place: Point) {
        self.places.push(place);
        if self.places.len() < self.needed() {
            return;
        }
        let places = std::mem::take(&mut self.places).into_iter();
        let ends: Vec<End> = places.map(|at| End::fixed(session, at)).collect();
        let added = match ends.as_slice() {
            [corner, to] => model::add(session, *corner, None, *to),
            [from, corner, to] => model::add(session, *corner, Some(*from), *to),
            _ => Ok(()),
        };
        self.problem = added.err();
    }

    /// The corner, the ends of the arms and all of it can be moved.
    fn handles(&mut self, canvas: &Canvas<'_>, session: &mut Session, angle: &Angle) {
        let name = angle.name();
        let arm = angle.from.as_ref().map_or("arm", |_| "second arm");
        let parts = ["corner", arm, "first arm"];
        let ends = angle.ends();
        let mut moved: Vec<End> = Vec::new();
        let mut is_let_go = false;
        for (part, end) in parts.into_iter().zip(&ends) {
            let hold = hold::end(canvas, session, &format!("{name}, {part}"), end);
            is_let_go |= hold.is_let_go;
            moved.push(hold.to.unwrap_or(**end));
        }
        let line = [angle.corner.at, angle.to.at];
        let name = format!("All of {name}");
        let all = hold::whole(canvas, session, &name, line, &ends);
        is_let_go |= all.is_let_go;
        let moved = angle.with_ends(all.to.unwrap_or(moved));
        if moved != *angle {
            self.problem = Angles::change(session, moved).err();
        }
        if is_let_go {
            session.settle();
        }
    }

    fn draw(canvas: &Canvas<'_>, session: &Session, angle: &Angle) {
        let (corner, to) = (angle.corner.at, angle.to.at);
        let from = match &angle.from {
            Some(from) => {
                canvas.line(corner, from.at);
                Some(from.at)
            }
            None => {
                let below = model::below(session, corner, to);
                if let Some(below) = below {
                    arc::dashed(canvas, canvas.to_screen(corner), canvas.to_screen(below));
                }
                below
            }
        };
        canvas.line(corner, to);
        let told = match model::measured(session, angle) {
            Ok(found) => {
                if let Some(from) = from {
                    let [corner, from, to] = [corner, from, to].map(|at| canvas.to_screen(at));
                    arc::paint(canvas, corner, from, to, found.value > 0.0);
                }
                AngleUnit::of(session).told(model::size(found).measured())
            }
            Err(why) => why,
        };
        canvas.label(corner, &format!("{}: {told}", angle.name()));
    }

    fn one(&mut self, ui: &mut Ui, session: &mut Session, angle: &Angle) {
        let name = angle.name();
        ui.label(RichText::new(&name).strong());
        match model::measured(session, angle) {
            Ok(found) => {
                let size = model::size(found).measured();
                let shown = angle::show(ui, session, &name, size);
                self.problem = shown.err().or(self.problem.take());
            }
            Err(why) => {
                ui.label(why);
            }
        }
        if ui.button(format!("Delete {name}")).clicked() {
            self.problem = Angles::delete(session, angle.number).err();
        }
        ui.add_space(8.0);
    }
}

impl Plugin for Protractor {
    fn key(&self) -> &'static str {
        Angle::KEY
    }

    fn name(&self) -> &'static str {
        "Protractor"
    }

    fn about(&self) -> &'static str {
        "Measure an angle, such as the swing of a pendulum."
    }

    fn search(&self) -> &'static str {
        "degrees radians slope tilt turn"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        Angles::of(session).err()
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self {
            from_down: self.from_down,
            ..Self::default()
        };
    }

    fn hint(&self, _session: &Session) -> String {
        let hint = match (self.from_down, self.places.len()) {
            (true, 0) => "Click the corner, such as the pivot of a pendulum.",
            (true, _) => "Click along the arm.",
            (false, 0) => "Click along one arm of the angle.",
            (false, 1) => "Click the corner.",
            (false, _) => "Click along the other arm.",
        };
        hint.into()
    }

    fn takes_touches(&self) -> bool {
        true
    }

    fn touch(&mut self, session: &mut Session, touch: Touch) {
        match touch {
            Touch::Click { at, .. } => self.put(session, at),
            Touch::Drag { from, to, .. } => self.draft = Some((from, to)),
            Touch::Drop { from, to, .. } => {
                self.draft = None;
                // A drag from the last place that was clicked goes on from there.
                if self.places.len() + 1 < self.needed() {
                    self.put(session, from);
                }
                self.put(session, to);
            }
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let angles = Angles::of(session).unwrap_or_default();
        for angle in &angles.all {
            Self::draw(canvas, session, angle);
            // A handle would take the click that chooses the next place.
            if self.places.is_empty() {
                self.handles(canvas, session, angle);
            }
        }
        for pair in self.places.windows(2) {
            canvas.line(pair[0], pair[1]);
        }
        let last = self.places.last().copied();
        if let Some((from, to)) = self.draft.or(last.zip(canvas.aim)) {
            canvas.line(from, to);
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let down = "From straight down, as for a pendulum";
        if ui.checkbox(&mut self.from_down, down).changed() {
            self.places.clear();
        }
        ui.add_space(8.0);
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        let angles = Angles::of(session).unwrap_or_default().all;
        if angles.is_empty() {
            ui.label("There are no angles yet.");
            return;
        }
        for angle in &angles {
            self.one(ui, session, angle);
        }
        ui.label(model::about_uncertainty(session, &angles));
        ui.label(model::SIGN);
    }

    fn columns(&self, session: &Session) -> Vec<Column> {
        model::columns(session)
    }
}
