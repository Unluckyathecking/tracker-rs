//! Arrows on the video for velocity and acceleration, and for momentum and net force once
//! the mass is known.
//!
//! The numbers are those of the graph and the table. The core's `bodies::vectors` works
//! velocities out anew from the places, without what the graph knows of clicks, followed
//! points and rectangles, so its ± would be another one. The tests hold both against each
//! other where they have to agree.

mod mass;
mod model;
mod paint;
mod steps;
mod vector;
mod words;
mod work;

use super::{Canvas, Plugin};
use crate::model::{Aim, Session};
use crate::ui::is_meant;
use crate::ui::theme::palette;
use eframe::egui::{Button, Checkbox, RichText, Role, Sense, TextEdit, Ui, WidgetInfo, vec2};
use model::{Kind, Settings};
use tracker_core::kinematics::State;
use tracker_core::notation::{self, seconds, written};
use work::{Drawn, Here, Work};

/// A box to type in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Mass,
    Half,
}

/// What has been typed and is not in the project, or not yet.
struct Typed {
    into: Field,
    /// The number of the object it was typed for.
    object: u32,
    text: String,
    refused: Option<String>,
}

/// What [`Work`] was worked out from: the project, the object, and how many points there
/// were and the last of them, as they come in while an object is being followed.
type Of = (u64, u32, usize, Option<State>);

#[derive(Default)]
pub struct Arrows {
    typed: Vec<Typed>,
    /// Why the last change was not made.
    problem: Option<String>,
    /// Worked out once for each change, and not for every look.
    work: Option<(Of, Work)>,
}

impl Typed {
    /// Put it in the project. What cannot be read stays in its box, with the reason.
    fn take(&mut self, session: &mut Session) -> bool {
        let done = match self.into {
            Field::Mass => Settings::set_mass(session, self.object, &self.text),
            Field::Half => Settings::set_half(session, self.object, &self.text),
        };
        self.refused = done.err();
        self.refused.is_none()
    }
}

impl Arrows {
    /// Everything typed so far, with the mass before its ±.
    fn take_all(&mut self, session: &mut Session) {
        self.typed.sort_by_key(|typed| typed.into as u8);
        let typed = self.typed.len();
        self.typed.retain_mut(|typed| !typed.take(session));
        // A mass below the old ± is right once the new ± is there.
        if self.typed.len() < typed {
            self.typed.retain_mut(|typed| !typed.take(session));
        }
    }

    fn work(&mut self, session: &Session) -> &Work {
        let rows = &session.analysis().rows;
        let object = session.chosen_object().number;
        let last = rows.last().map(|row| row.state);
        let of = (session.revision(), object, rows.len(), last);
        if self.work.as_ref().is_none_or(|(old, _)| *old != of) {
            self.work = None;
        }
        &self.work.get_or_insert_with(|| (of, Work::of(session))).1
    }

    /// A box that shows what is saved until something is typed.
    fn field(&mut self, ui: &mut Ui, session: &mut Session, into: Field, name: &str) {
        let object = session.chosen_object().number;
        let mass = Settings::of(session).unwrap_or_default();
        let mass = mass.mass(session, object);
        let (saved, hint) = match into {
            Field::Mass => (mass.map(|mass| mass.kilograms), "e.g. 58 g"),
            Field::Half => (
                mass.map(|mass| mass.half).filter(|half| *half > 0.0),
                "e.g. 1 g",
            ),
        };
        let turn = notation::now().units.turn("kg");
        let saved = saved.map_or(String::new(), |number| {
            written(&turn.value(number).to_string())
        });
        let is_this = |typed: &Typed| typed.into == into && typed.object == object;
        let typed = self.typed.iter().find(|typed| is_this(typed));
        let mut text = typed.map_or(saved, |typed| typed.text.clone());
        let field = ui
            .horizontal_wrapped(|ui| {
                let label = ui.label(name);
                let field = TextEdit::singleline(&mut text)
                    .id_salt(("arrows", into as u8, object))
                    .hint_text(hint)
                    .desired_width(80.0);
                let field = ui.add(field).labelled_by(label.id);
                ui.label(&turn.unit);
                field
            })
            .inner;
        if field.changed() {
            self.typed.retain(|typed| !is_this(typed));
            self.typed.push(Typed {
                into,
                object,
                text,
                refused: None,
            });
        }
        if field.lost_focus() {
            self.take_all(session);
        }
        let refused = self.typed.iter().find(|typed| is_this(typed));
        if let Some(why) = refused.and_then(|typed| typed.refused.as_ref()) {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
    }

    /// One kind of arrow: whether it is drawn, how long, and what it is now.
    fn kind(&mut self, ui: &mut Ui, session: &mut Session, kind: Kind, can_be: bool) {
        let settings = Settings::of(session).unwrap_or_default();
        let mut is_on = settings.look(kind).is_on;
        let name = format!("{} arrow", kind.name());
        ui.horizontal_wrapped(|ui| {
            let tick = ui.add_enabled(can_be, Checkbox::new(&mut is_on, &name));
            if tick.changed() {
                self.problem = Settings::turn(session, kind, is_on).err();
            }
            if is_on && can_be {
                let (room, _) = ui.allocate_exact_size(vec2(28.0, 14.0), Sense::hover());
                paint::sample(ui.painter(), room, kind);
            }
        });
        if !(is_on && can_be) {
            return;
        }
        let picture = (session.clip.width, session.clip.height);
        let every_frame = settings.every_frame;
        let frame = session.frame();
        let work = self.work(session);
        let length = work.length(kind);
        let of_kind = |here: &Here| here.arrows.iter().position(|a| a.kind == kind);
        let here = work.at(frame);
        let now = here.and_then(|here| Some(&here.arrows[of_kind(here)?]));
        let alert = palette(ui).on_alert;
        match now {
            Some(arrow) => {
                ui.label(RichText::new(words::reading(arrow, &work.unit)).strong());
                if let Some(remark) = words::remark(arrow, picture) {
                    ui.label(RichText::new(remark).color(alert));
                }
            }
            None if here.is_some() => {
                ui.label("There is none at this point. It takes three points or more.");
            }
            None => {}
        }
        if every_frame {
            let is_left_out = |here: &&Here| {
                of_kind(here).is_some_and(|n| !matches!(here.arrows[n].drawn, Drawn::Arrow(_)))
            };
            let count = work.before(frame).iter().filter(is_left_out).count();
            if let Some(told) = words::left_out(kind, count) {
                ui.label(RichText::new(told).size(13.0));
            }
        }
        let Some(length) = length else { return };
        let told = words::length(kind, length, &work.unit);
        ui.horizontal_wrapped(|ui| {
            let changes = [
                ("Shorter", steps::shorter(length)),
                ("Longer", steps::longer(length)),
            ];
            for (what, to) in changes {
                let can = to != length;
                let button = ui.add_enabled(can, Button::new(what));
                // All kinds have these, and a name has to tell which it is.
                let said = format!("{what} {}", name.to_lowercase());
                button.widget_info(|| WidgetInfo::labeled(Role::Button, can, &said));
                if is_meant(&button) {
                    self.problem = Settings::set_length(session, kind, to).err();
                }
            }
        });
        ui.label(RichText::new(told).size(13.0));
        ui.add_space(6.0);
    }

    fn with_mass(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Err(why) = model::metres(session) {
            ui.label(why);
            return;
        }
        let of = match session.has_several() {
            true => format!("Mass of {}", session.chosen_object().name),
            false => "Mass".into(),
        };
        self.field(ui, session, Field::Mass, &of);
        self.field(ui, session, Field::Half, "± on this mass");
        let settings = Settings::of(session).unwrap_or_default();
        let object = session.chosen_object().number;
        let has_mass = settings.mass(session, object).is_some();
        if !has_mass {
            ui.label("Type the mass, in g or kg, to turn on the next two.");
        }
        for kind in [Kind::Momentum, Kind::Force] {
            self.kind(ui, session, kind, has_mass);
        }
    }

    fn choices(&mut self, ui: &mut Ui, session: &mut Session) {
        let settings = Settings::of(session).unwrap_or_default();
        let mut every = settings.every_frame;
        if ui
            .checkbox(&mut every, "Arrows of every frame so far")
            .changed()
        {
            self.problem = Settings::set_every_frame(session, every).err();
        }
        let mut stay = settings.stay;
        if ui.checkbox(&mut stay, "Keep them on the video").changed() {
            self.problem = Settings::set_stay(session, stay).err();
        }
        if stay {
            ui.label("They stay there when you leave this tool.");
        }
        if settings.has_lengths() && is_meant(&ui.button("Reset how long arrows are")) {
            self.problem = Settings::forget_lengths(session).err();
        }
    }
}

/// What is wrong with what the arrows are worked out from.
fn warnings(ui: &mut Ui, session: &Session) {
    let alert = palette(ui).on_alert;
    for doubt in session.analysis().doubts.iter().filter(|d| d.is_warning()) {
        ui.label(RichText::new(doubt.to_string()).color(alert));
    }
    if let Some(doubt) = session.project().distance_doubt() {
        ui.label(RichText::new(doubt).color(alert));
    }
}

impl Plugin for Arrows {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Arrows"
    }

    fn about(&self) -> &'static str {
        "Draw velocity, acceleration and net force on the video, at the object."
    }

    fn search(&self) -> &'static str {
        "vector speed newton"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        session
            .needs_still_camera()
            .or_else(|| Settings::of(session).err())
    }

    fn leave(&mut self, session: &mut Session) {
        // Escape and a click elsewhere come here before the box says that it is left.
        self.take_all(session);
        *self = Self::default();
    }

    fn hint(&self, _session: &Session) -> String {
        "Choose the arrows, then move along the video.".into()
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let Ok(settings) = Settings::of(session) else {
            return;
        };
        // They would be in the way of what has to be clicked.
        let is_busy = matches!(
            session.aim(),
            Aim::Length | Aim::Object(_) | Aim::Outline | Aim::Circle
        );
        if is_busy || !(canvas.is_active || settings.stay) {
            return;
        }
        let Some(frame) = canvas.frame else { return };
        let work = self.work(session);
        if settings.every_frame {
            for here in work.before(frame) {
                paint::passed(canvas, here);
            }
        }
        if let Some(here) = work.at(frame) {
            paint::now(canvas, here);
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        warnings(ui, session);
        let frame = session.frame();
        let here = self.work(session).at(frame);
        let to_check = here.is_some_and(|here| here.to_check);
        ui.label(here.map_or(
            "There is no point in this frame. Move along the video to one.".into(),
            |here| RichText::new(format!("At {}", seconds(here.time, 2))).strong(),
        ));
        for kind in [Kind::Velocity, Kind::Acceleration] {
            self.kind(ui, session, kind, true);
        }
        // Under the numbers, which a small window has to show first.
        if to_check {
            ui.label(words::HERE_UNCHECKED);
        }
        ui.add_space(8.0);
        self.with_mass(ui, session);
        ui.add_space(8.0);
        self.choices(ui, session);
        let small = |text: &str| RichText::new(text).size(13.0);
        if session.has_several() {
            ui.add_space(8.0);
            let name = &session.chosen_object().name;
            ui.label(small(&format!(
                "The arrows are those of {name} only. Choose another object to see its arrows. \
                 Each has its own mass."
            )));
        }
        if let Some(from) = session.measured_from() {
            ui.label(small(from));
        }
        let has_force = Settings::of(session).is_ok_and(|s| s.look(Kind::Force).is_on);
        for text in words::about(session, has_force) {
            ui.add_space(4.0);
            ui.label(small(text));
        }
    }
}

#[cfg(test)]
mod tests;
