//! The protractor: the angle between two arms that meet at a corner.

mod model;

use super::{Canvas, Plugin, Touch};
use crate::model::Session;
use crate::ui::is_meant;
use crate::ui::theme::palette;
use eframe::egui::{Color32, FontId, Pos2, RichText, Shape, Stroke, Ui, Vec2, vec2};
use model::{Angle, Angles};
use tracker_core::geom::Point;
use tracker_core::table::Column;

#[derive(Default)]
pub struct Protractor {
    /// The corner and then an end, while the rest is being chosen.
    placed: Vec<Point>,
    /// An arm that is still being dragged out.
    draft: Option<(Point, Point)>,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl Protractor {
    fn place(&mut self, session: &mut Session, at: Point) {
        self.placed
            .extend(model::next_place(session, &self.placed, at));
        if let [corner, first, second] = self.placed[..] {
            self.placed.clear();
            self.problem = Angles::add(session, corner, [first, second]).err();
        }
    }

    /// The corner and both ends can be moved.
    fn handles(&mut self, canvas: &Canvas<'_>, session: &mut Session, angle: Angle) {
        let name = angle.name();
        let corner = canvas.handle(&format!("{name}, corner"), angle.corner);
        let first = canvas.handle(&format!("{name}, first end"), angle.ends[0]);
        let second = canvas.handle(&format!("{name}, second end"), angle.ends[1]);
        if corner.to.or(first.to).or(second.to).is_some() {
            let moved = Angle {
                corner: corner.to.unwrap_or(angle.corner),
                ends: [
                    first.to.unwrap_or(angle.ends[0]),
                    second.to.unwrap_or(angle.ends[1]),
                ],
                ..angle
            };
            self.problem = Angles::change(session, moved).err();
        }
        if corner.is_let_go || first.is_let_go || second.is_let_go {
            session.settle();
        }
    }
}

/// The two arms, an arc between them, and the reading on the side where no arm is.
fn draw(canvas: &Canvas<'_>, angle: &Angle, text: &str) {
    const FURTHEST: f32 = 26.0;
    let corner = canvas.to_screen(angle.corner);
    let arms = angle.ends.map(|end| canvas.to_screen(end) - corner);
    for end in angle.ends {
        canvas.line(angle.corner, end);
    }
    let radius = FURTHEST.min(0.5 * arms[0].length().min(arms[1].length()));
    // How far round the other arm is, by the shorter way.
    let [a, b] = arms;
    let turn = (a.x * b.y - a.y * b.x).atan2(a.dot(b));
    let on_arc =
        |part: f32| -> Pos2 { corner + radius * Vec2::angled(arms[0].angle() + part * turn) };
    let arc: Vec<Pos2> = (0..=24).map(|k| on_arc(k as f32 / 24.0)).collect();
    let width = if canvas.is_active { 2.0 } else { 1.0 };
    let edge = Stroke::new(width + 2.0, Color32::from_black_alpha(170));
    let painter = canvas.painter();
    painter.add(Shape::line(arc.clone(), edge));
    painter.add(Shape::line(arc, Stroke::new(width, canvas.colour())));

    let font = FontId::proportional(13.5);
    let words = painter.layout_no_wrap(text.into(), font, Color32::WHITE);
    let room = 0.5 * words.size() + vec2(18.0, 16.0);
    let away = -Vec2::angled(arms[0].angle() + 0.5 * turn);
    // The canvas puts a label this much above the place it is given.
    let at = away * room + vec2(0.0, 18.0);
    let at = Point::new(f64::from(at.x), f64::from(at.y)) * (1.0 / f64::from(canvas.scale()));
    canvas.label_beside(angle.corner, angle.corner + at, text);
}

impl Plugin for Protractor {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Protractor"
    }

    fn about(&self) -> &'static str {
        "Measure the angle between two arms."
    }

    fn search(&self) -> &'static str {
        "degrees slope direction corner turn"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        session
            .needs_still_camera()
            .or_else(|| Angles::of(session).err())
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn hint(&self, _session: &Session) -> String {
        match self.placed.len() {
            0 => "Click the corner of the angle.",
            1 => "Click the end of one arm.",
            _ => "Click the end of the other arm.",
        }
        .into()
    }

    fn takes_touches(&self) -> bool {
        true
    }

    /// A drag goes along an arm, and the first one starts from the corner.
    fn touch(&mut self, session: &mut Session, touch: Touch) {
        match touch {
            Touch::Click { at, .. } => self.place(session, at),
            Touch::Drag { from, to, .. } => {
                let corner = self.placed.first().copied();
                self.draft = Some((corner.unwrap_or(from), to));
            }
            Touch::Drop { from, to, .. } => {
                self.draft = None;
                if self.placed.is_empty() {
                    self.place(session, from);
                }
                self.place(session, to);
            }
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let angles = Angles::of(session).unwrap_or_default();
        for angle in angles.all {
            // The panel has room to say why there is none.
            let text = match model::size(session, &angle) {
                Ok(_) => model::reading(session, &angle),
                Err(_) => "no reading".into(),
            };
            draw(canvas, &angle, &format!("{}: {text}", angle.name()));
            // A handle would take the click that chooses the next place.
            if self.placed.is_empty() {
                self.handles(canvas, session, angle);
            }
        }
        let corner = self.placed.first().copied();
        if let [corner, first] = self.placed[..] {
            canvas.line(corner, first);
        }
        if let Some((from, to)) = self.draft.or(corner.zip(canvas.aim)) {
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
        let angles = Angles::of(session).unwrap_or_default();
        if angles.all.is_empty() {
            ui.label("There are no angles yet.");
            return;
        }
        // Above the angles, or many of them would push it out of sight.
        ui.label(model::about_camera(session));
        ui.add_space(8.0);
        for angle in angles.all {
            let name = angle.name();
            ui.label(RichText::new(&name).strong());
            ui.label(model::reading(session, &angle));
            if is_meant(&ui.button(format!("Delete {name}"))) {
                self.problem = Angles::delete(session, angle.number).err();
            }
            ui.add_space(8.0);
        }
        ui.label(model::about_uncertainty(session));
    }

    fn columns(&self, session: &Session) -> Vec<Column> {
        model::columns(session)
    }
}
