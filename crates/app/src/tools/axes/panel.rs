//! What stands beside the video while the axes are in hand.

use super::field::{add, in_sight};
use super::{About, Axes, Line, Words};
use crate::model::axes::{KEY, Meaning};
use crate::model::{Session, told, typed};
use crate::ui::theme::palette;
use eframe::egui::{Button, Key, RichText, Ui};
use tracker_core::calibration::Scale;
use tracker_core::geom::{Measured, Point};

const GAP: f32 = 10.0;

const LEFT_OUT: &str = "The ± of the results does not include how the axes were placed or \
                        turned. Turned by 1°, they put about 2 % of one direction into the other.";

impl Axes {
    pub(super) fn show(&mut self, ui: &mut Ui, session: &mut Session) {
        // Pressing a button takes what was typed. If the words changed there and then,
        // the button would slip away from under the pointer before it is let go.
        if ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            ui.ctx().request_repaint();
        } else {
            self.words = self.words_now(session);
        }
        // Each is always one part of the panel, so that the names of those below stay the
        // same whatever comes and goes in it.
        ui.vertical(|ui| self.by_line(ui, session));
        self.tell(ui, About::Line);
        if self.line != Line::None {
            return;
        }
        ui.add_space(GAP);
        self.by_angle(ui, session);
        ui.add_space(GAP);
        self.zero(ui, session);
        ui.add_space(GAP);
        self.look(ui, session);
        ui.add_space(GAP);
        ui.label(LEFT_OUT);
    }

    /// What came of the last change, beside what it was made with and in sight.
    fn tell(&mut self, ui: &mut Ui, about: About) {
        ui.vertical(|ui| {
            let Some(said) = self.words.said.as_mut().filter(|said| said.about == about) else {
                return;
            };
            let p = palette(ui);
            let ink = if said.is_problem { p.on_alert } else { p.ink };
            let label = ui.label(RichText::new(&said.text).color(ink));
            if std::mem::take(&mut said.is_new) {
                label.scroll_to_me(None);
            }
        });
    }

    fn words_now(&mut self, session: &Session) -> Words {
        let now = session.revision();
        let said = self.said.take().or(self.words.said.take());
        let is_placed = session.project().calibration.origin.is_some();
        let has_points = !session.object().marks.is_empty();
        Words {
            said: said.filter(|said| said.revision == now),
            known: session.known_line_off().map(|(off, axis)| {
                let off = degrees(Measured::new(off.value.abs(), off.sigma));
                format!(
                    "The line of known length is {off} away from the {axis} axis. If it was \
                     meant to lie along it, turn the axes to match."
                )
            }),
            directions: session.about_directions(),
            zero: match (is_placed, has_points) {
                (true, _) => "Zero is where you put it.",
                (false, true) => "Zero is at the first point.",
                (false, false) => {
                    "Zero is at the bottom left corner. It moves to the first point once there \
                     is one."
                }
            },
        }
    }

    fn by_line(&mut self, ui: &mut Ui, session: &mut Session) {
        match self.line {
            Line::None => {
                if in_sight(ui.button("Turn them by a line")).clicked() {
                    self.line = Line::Drawing(None);
                }
                self.known_line(ui, session);
            }
            Line::Drawing(_) => {
                ui.label(
                    "Draw a line in the picture along something that is really level or \
                     upright, or along a slope. A longer line gives a better angle.",
                );
                self.stop(ui);
            }
            Line::Drawn(from, to) => {
                match session.line_angle(from, to) {
                    Ok(angle) => {
                        let from_what = from_what(session);
                        ui.label(format!("The line is at {} {from_what}.", degrees(angle)));
                        self.meanings(ui, session, from, to);
                    }
                    Err(why) => {
                        ui.label(why);
                    }
                }
                self.stop(ui);
            }
        }
    }

    fn stop(&mut self, ui: &mut Ui) {
        ui.add_space(GAP);
        if in_sight(ui.button("Forget the line")).clicked() {
            self.line = Line::None;
            self.draft = None;
        }
    }

    fn meanings(&mut self, ui: &mut Ui, session: &mut Session, from: Point, to: Point) {
        for (meaning, name, done) in [
            (Meaning::Level, "This line is level", "your line is level"),
            (
                Meaning::Upright,
                "This line is upright",
                "your line is upright",
            ),
            (
                Meaning::AlongX,
                "x goes along this line",
                "x goes along your line, from its first end to its last",
            ),
        ] {
            if in_sight(ui.button(name)).clicked() {
                let turned = session.turn_axes_by_line(from, to, meaning);
                if turned.is_ok() {
                    self.line = Line::None;
                }
                let done = turned.map(|()| format!("The axes are turned so that {done}."));
                self.say(session, About::Line, done);
            }
        }
    }

    fn known_line(&mut self, ui: &mut Ui, session: &mut Session) {
        let Some(known) = &self.words.known else {
            return;
        };
        ui.label(known);
        if in_sight(ui.button("Match the known length")).clicked() {
            let done = session.match_known_line();
            let text = "The axes are turned to match the line of known length.";
            self.say(session, About::Line, done.map(|()| text.into()));
        }
    }

    fn by_angle(&mut self, ui: &mut Ui, session: &mut Session) {
        let now = short(session.project().calibration.angle.to_degrees(), 2);
        ui.horizontal(|ui| {
            ui.label("Angle");
            // Before the button, which turns what there is by then.
            if let Some(text) = self.angle.show(ui, "Angle of the axes in degrees", &now) {
                let done = typed::angle(&text).and_then(|angle| session.set_axes_angle(angle));
                self.say(
                    session,
                    About::Angle,
                    done.map(|()| "The axes are turned.".into()),
                );
            }
            ui.label("°");
            if in_sight(ui.button("Turn right round")).clicked() {
                let angle = session.project().calibration.angle;
                let done = session.set_axes_angle(angle + std::f64::consts::PI);
                let text = "Both axes point the other way now.";
                self.say(session, About::Angle, done.map(|()| text.into()));
            }
        });
        self.tell(ui, About::Angle);
        ui.label(format!(
            "The angle of the x axis is measured {}. Anticlockwise is positive.",
            from_what(session)
        ));
        ui.label(&self.words.directions);
    }

    fn zero(&mut self, ui: &mut Ui, session: &mut Session) {
        let is_placed = session.project().calibration.origin.is_some();
        ui.label(self.words.zero);
        let zero = session.project().zero().place;
        let mut to = None;
        for (field, name, words, now) in [
            (0, "Zero from the left edge", "px from the left", zero.x),
            (1, "Zero from the top edge", "px down from the top", zero.y),
        ] {
            ui.horizontal(|ui| {
                let typed = self.place[field].show(ui, name, &short(now, 2));
                to = to.take().or(typed.map(|text| (field, text)));
                ui.label(words);
            });
        }
        if let Some((field, text)) = to {
            let done = typed::pixels(&text).and_then(|at| {
                session.put_zero(match field {
                    0 => Point { x: at, ..zero },
                    _ => Point { y: at, ..zero },
                })
            });
            self.say(
                session,
                About::Zero,
                done.map(|()| "Zero has moved.".into()),
            );
        }
        self.tell(ui, About::Zero);
        ui.label("Or move it from where it is now:");
        self.move_zero(ui, session);
        let free = Button::new("Put zero at the first point");
        if in_sight(ui.add_enabled(is_placed, free)).clicked() {
            session.free_zero();
        }
    }

    /// By real distances, from where it is now.
    fn move_zero(&mut self, ui: &mut Ui, session: &mut Session) {
        let unit = session.project().calibration.unit().to_owned();
        let mut go = false;
        for (by, axis) in self.by.iter_mut().zip(["x", "y"]) {
            ui.horizontal(|ui| {
                let field = add(ui, by, &format!("Move zero along {axis}"));
                go |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                ui.label(format!("{unit} along {axis}"));
            });
        }
        go |= in_sight(ui.button("Move zero by this much")).clicked();
        if !go {
            return;
        }
        let [x, y] = &self.by;
        let by = typed::distance(x, &unit)
            .and_then(|x| Ok(Point::new(x, typed::distance(y, &unit)?)))
            .and_then(|by| {
                let is_some = by != Point::default();
                is_some.then_some(by).ok_or("Type how far first.".into())
            });
        let done = by.and_then(|by| session.move_zero_by(by));
        if done.is_ok() {
            self.by = Default::default();
        }
        self.say(
            session,
            About::Zero,
            done.map(|()| "Zero has moved.".into()),
        );
    }

    fn look(&mut self, ui: &mut Ui, session: &mut Session) {
        let mut look = session.axes_look();
        let mut shown = !look.hidden;
        if in_sight(ui.checkbox(&mut shown, "Show the axes")).changed() {
            look.hidden = !shown;
            let label = if shown {
                "showing the axes"
            } else {
                "hiding the axes"
            };
            if let Err(why) = session.set_part(KEY, label, &look) {
                self.say(session, About::Look, Err(why));
            }
        }
        if in_sight(ui.checkbox(&mut look.grid, "Show a grid")).changed() {
            let label = if look.grid {
                "showing the grid"
            } else {
                "hiding the grid"
            };
            if let Err(why) = session.set_part(KEY, label, &look) {
                self.say(session, About::Look, Err(why));
            }
        }
        if let Some(square) = self.square.as_ref().filter(|_| look.grid) {
            ui.label(format!(
                "The grid is lined up with the axes. Each square is {square}."
            ));
        }
        self.tell(ui, About::Look);
        if look.hidden {
            ui.label("The graph and the table still use them.");
        }
    }
}

/// What the angle is measured from.
fn from_what(session: &Session) -> &'static str {
    match session.project().calibration.scale {
        Some(Scale::Rectangle { .. }) => "from the bottom edge of the rectangle",
        _ => "from the bottom edge of the picture",
    }
}

fn degrees(angle: Measured) -> String {
    let (value, sigma) = (angle.value.to_degrees(), angle.sigma.to_degrees());
    told(Measured::new(value, sigma), "°")
}

/// A number for a box, with no more digits than it needs.
fn short(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.replace('-', "−")
    }
}
