//! The collision tool: momentum and kinetic energy before and after two objects meet.

mod mass;
mod model;
mod panel;
mod reading;
mod seen;
#[cfg(test)]
mod tests;

use super::Plugin;
use crate::model::{Listed, Session};
use crate::ui::theme::palette;
use eframe::egui::{RichText, TextEdit, Ui};
use mass::{read_mass, write_mass};
use model::Choice;
use reading::Reading;
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Collisions {
    /// What comes of the project in this state.
    found: Option<(u64, Result<Reading, String>)>,
    /// Masses that are being typed, by the lasting number of the object.
    typed: BTreeMap<u32, String>,
    /// The tool has just been opened.
    is_new: bool,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl Plugin for Collisions {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Collision"
    }

    fn about(&self) -> &'static str {
        "Compare the momentum and energy of two objects before and after they meet."
    }

    fn search(&self) -> &'static str {
        "momentum kinetic energy conservation mass crash bounce elastic inelastic restitution \
         trolley"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        session
            .needs_still_camera()
            .or_else(|| model::why_not(session))
    }

    fn enter(&mut self, _session: &mut Session) {
        self.is_new = true;
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn hint(&self, _session: &Session) -> String {
        "Type both masses. The result is beside the video.".into()
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let now = session.revision();
        let kept = self.found.take().filter(|(revision, _)| *revision == now);
        let found = kept.map_or_else(|| reading::read(session), |(_, found)| found);
        match &found {
            Ok(reading) => self.show(ui, session, reading),
            Err(why) => {
                ui.label(why);
            }
        }
        if session.revision() != now {
            ui.ctx().request_repaint();
        }
        self.found = Some((now, found));
    }
}

impl Collisions {
    fn show(&mut self, ui: &mut Ui, session: &mut Session, reading: &Reading) {
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        if let Some(objects) = panel::objects(ui, session, reading) {
            self.save(session, "objects of a collision", |choice| Choice {
                objects: Some(objects),
                sides: None,
                ..choice
            });
        }
        let mut are_read = true;
        for object in &reading.objects {
            are_read &= self.mass(ui, session, object);
        }
        self.is_new = false;
        if are_read {
            panel::result(ui, reading);
        }
        if let Some(sides) = panel::frames(ui, session, reading) {
            let numbers = [0, 1].map(|k| reading.objects[k].number);
            self.save(session, "frames of a collision", |choice| Choice {
                // Frames only mean something for the two that they were chosen for.
                objects: sides.map(|_| numbers).or(choice.objects),
                sides,
                ..choice
            });
        }
        panel::words(ui, reading);
    }

    fn save(
        &mut self,
        session: &mut Session,
        label: &'static str,
        change: impl FnOnce(Choice) -> Choice,
    ) {
        let choice = Choice::of(session);
        let saved = choice.and_then(|choice| change(choice).save(session, label));
        self.problem = saved.err();
    }

    /// The box for a mass. What is typed counts from letter to letter, as soon as it is a
    /// mass. Returns whether it is one, or has been left as it was.
    fn mass(&mut self, ui: &mut Ui, session: &mut Session, object: &Listed) -> bool {
        let (number, name) = (object.number, &object.name);
        let known = model::mass(session, object);
        // Undo has changed it since.
        let is_old = |text: &String| read_mass(text).is_ok_and(|mass| Some(mass) != known);
        if self.typed.get(&number).is_some_and(is_old) {
            self.typed.remove(&number);
        }
        let typed = self.typed.get(&number).cloned();
        let mut text = typed.unwrap_or_else(|| known.map(write_mass).unwrap_or_default());
        let edit = ui.horizontal_wrapped(|ui| {
            let label = ui.label(format!("Mass of {name}"));
            let edit = TextEdit::singleline(&mut text)
                .id_salt(("mass", number))
                .hint_text("such as 200 g")
                .char_limit(40)
                .desired_width(130.0);
            ui.add(edit).labelled_by(label.id)
        });
        let edit = edit.inner;
        if self.is_new && known.is_none() {
            edit.request_focus();
            // Only the first one that is missing.
            self.is_new = false;
        }
        if edit.gained_focus() {
            session.settle();
        }
        let read = read_mass(&text);
        if edit.changed() {
            if let Ok(mass) = read {
                self.problem = model::set_mass(session, object, mass).err();
            }
            self.typed.insert(number, text.clone());
        }
        if edit.lost_focus() {
            session.settle();
            if read.is_ok() || text.trim().is_empty() {
                self.typed.remove(&number);
            }
        }
        let is_wrong = self.typed.contains_key(&number) && read.is_err();
        if let Err(why) = &read
            && is_wrong
        {
            ui.label(RichText::new(why).small().color(palette(ui).on_alert));
        }
        !is_wrong
    }
}
