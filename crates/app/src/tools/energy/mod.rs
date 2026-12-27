//! Energy: kinetic, change in potential, and their sum, from a mass that is typed.

mod model;
mod words;
mod work;

use super::Plugin;
use crate::model::{Session, told};
use crate::ui::theme::palette;
use eframe::egui::{RichText, TextEdit, Ui};
use model::{Settings, Work};
use tracker_core::notation::{self, seconds, written};
use tracker_core::table::Column;

/// A box to type in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Mass,
    Half,
    Gravity,
}

/// What has been typed and is not in the project, or not yet.
struct Typed {
    into: Field,
    /// The number of the object it was typed for.
    object: u32,
    text: String,
    refused: Option<String>,
}

#[derive(Default)]
pub struct Energy {
    typed: Vec<Typed>,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl Typed {
    /// Put it in the project. What cannot be read stays in its box, with the reason.
    fn take(&mut self, session: &mut Session) -> bool {
        let done = match self.into {
            Field::Mass => Settings::set_mass(session, self.object, &self.text),
            Field::Half => Settings::set_half(session, self.object, &self.text),
            Field::Gravity => Settings::set_gravity(session, &self.text),
        };
        self.refused = done.err();
        self.refused.is_none()
    }
}

impl Energy {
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

    /// A box that shows what is saved until something is typed.
    fn field(&mut self, ui: &mut Ui, session: &mut Session, into: Field, name: &str, unit: &str) {
        let object = session.chosen_object().number;
        let settings = Settings::of(session).unwrap_or_default();
        let mass = settings.mass(session, object);
        let turn = notation::now().units.turn("kg");
        let in_box = |kilograms: f64| written(&turn.value(kilograms).to_string());
        let saved = match into {
            Field::Mass => mass.map_or(String::new(), |mass| in_box(mass.kilograms)),
            Field::Half => mass
                .filter(|mass| mass.half > 0.0)
                .map_or(String::new(), |mass| in_box(mass.half)),
            Field::Gravity => words::gravity(&settings),
        };
        let usual = words::gravity(&Settings::default());
        let is_this = |typed: &Typed| typed.into == into && typed.object == object;
        let typed = self.typed.iter().position(is_this);
        let mut text = typed.map_or(saved, |k| self.typed[k].text.clone());
        let hint = match into {
            Field::Mass => "e.g. 58 g",
            Field::Half => "e.g. 1 g",
            Field::Gravity => &usual,
        };
        let field = ui
            .horizontal_wrapped(|ui| {
                let label = ui.label(name);
                let field = TextEdit::singleline(&mut text)
                    .id_salt(("energy", into as u8, object))
                    .hint_text(hint)
                    .desired_width(80.0);
                let field = ui.add(field).labelled_by(label.id);
                ui.label(unit);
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

    fn height(&mut self, ui: &mut Ui, session: &mut Session) {
        let settings = Settings::of(session).unwrap_or_default();
        let before = settings.is_upright(session);
        let mut is_up = before;
        let tick = ui.checkbox(&mut is_up, "y is straight up");
        if tick.changed() {
            self.problem = Settings::set_upright(session, is_up).err();
        }
        if !before {
            ui.label(RichText::new(words::NOT_UPRIGHT).color(palette(ui).on_alert));
            if settings.upright.is_none_or(|said| said.is_up) {
                let has_rectangle = session.project().calibration.has_rectangle();
                ui.label(if has_rectangle {
                    words::ALONG_RECTANGLE
                } else {
                    words::TURNED
                });
            }
        }
    }
}

/// The energies at the frame on show.
fn now(ui: &mut Ui, session: &Session, work: &Work<'_>) {
    let rows = &session.analysis().rows;
    let here = rows.iter().find(|row| row.frame == session.frame());
    let Some(row) = here else {
        ui.label("There is no point in this frame. Move along the video to one.");
        return;
    };
    let Some(energies) = work.at(row) else {
        ui.label("There is no speed at this point, so no energy. It takes three points or more.");
        return;
    };
    ui.label(RichText::new(format!("At {}", seconds(row.state.time, 2))).strong());
    let mut line = |name: &str, energy| {
        // The number, its ± and its unit stay on one line.
        let energy = told(energy, "J").replace(' ', "\u{a0}");
        ui.label(format!("{name}: {energy}"));
    };
    line("Kinetic energy", energies.kinetic);
    if let Some(potential) = energies.potential {
        line("Change in potential energy", potential);
    }
    if let Some(sum) = energies.sum {
        line("Sum of both", sum);
    }
    if row.to_check {
        ui.label(words::HERE_UNCHECKED);
    }
}

fn over_the_clip(ui: &mut Ui, session: &Session, work: &Work<'_>) {
    let Some(change) = work.change() else {
        return;
    };
    ui.add_space(8.0);
    ui.label(words::change(&change));
    match model::why_no_verdict(session) {
        Some(why) => ui.label(RichText::new(why).color(palette(ui).on_alert)),
        None => {
            let told = ui.label(words::verdict(change.verdict));
            if model::has_to_check(session) {
                ui.label(words::UNCHECKED);
            }
            told
        }
    };
}

impl Plugin for Energy {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Energy"
    }

    fn about(&self) -> &'static str {
        "Type a mass to get kinetic energy, the change in potential energy, and their sum."
    }

    fn search(&self) -> &'static str {
        "joule gravitational height work conservation gpe ke pe"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        Settings::of(session)
            .and_then(|_| model::metres(session))
            .err()
    }

    fn leave(&mut self, session: &mut Session) {
        // Escape and a click elsewhere come here before the box says that it is left.
        self.take_all(session);
        *self = Self::default();
    }

    fn hint(&self, _session: &Session) -> String {
        "Type the mass, then move along the video.".into()
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let alert = palette(ui).on_alert;
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(alert));
        }
        let name = session.chosen_object().name.clone();
        let of = match session.has_several() {
            true => format!("Mass of {name}"),
            false => "Mass".into(),
        };
        let kilograms = notation::now().units.turn("kg").unit;
        self.field(ui, session, Field::Mass, &of, &kilograms);
        self.field(ui, session, Field::Half, "± on this mass", &kilograms);
        if let Some(work) = Work::of(session) {
            ui.add_space(8.0);
            for doubt in session.analysis().doubts.iter().filter(|d| d.is_warning()) {
                ui.label(RichText::new(doubt.to_string()).color(alert));
            }
            if let Some(doubt) = session.project().distance_doubt() {
                ui.label(RichText::new(doubt).color(alert));
            }
            now(ui, session, &work);
            over_the_clip(ui, session, &work);
        } else {
            ui.label("You can type it in g or kg. Its ± is how far out it could be.");
        }
        ui.add_space(8.0);
        self.height(ui, session);
        if Settings::of(session).is_ok_and(|settings| settings.is_upright(session)) {
            self.field(ui, session, Field::Gravity, "g", &words::gravity_unit());
        }
        let small = |text: &str| RichText::new(text).size(13.0);
        if session.has_several() {
            ui.add_space(8.0);
            let told = format!(
                "All this is for {name} only. Each object has its own mass: choose another \
                 object to type its mass. A saved table has the energies of the object that is \
                 chosen."
            );
            ui.label(small(&told));
        }
        if let Some(from) = session.measured_from() {
            ui.label(small(from));
        }
        if let Some(work) = Work::of(session) {
            for text in words::about(session, &work) {
                ui.add_space(4.0);
                ui.label(small(&text));
            }
        }
    }

    fn columns(&self, session: &Session) -> Vec<Column> {
        model::columns(session)
    }
}

#[cfg(test)]
mod tests;
