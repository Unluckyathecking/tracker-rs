//! The centre of mass of two or more objects, from masses that are typed.

mod mass;
mod model;
mod panel;
mod seen;
#[cfg(test)]
mod tests;
mod work;

use super::{Canvas, GraphLine, Plugin};
use crate::model::{Listed, Session};
use crate::ui::theme::palette;
use eframe::egui::{RichText, TextEdit, Ui};
use mass::{read_mass, write_mass};
use model::Choice;
use panel::Asked;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use tracker_core::table::Column;
use work::{Found, Lacking};

const NAME: &str = "Centre of mass";

type Looked = Rc<Result<Found, Lacking>>;

#[derive(Default)]
pub struct CentreOfMass {
    /// What comes of the project in this state. Kept, as the window is drawn many times a
    /// second.
    looked: RefCell<Option<(u64, Looked)>>,
    /// Masses that are being typed, by the lasting number of the object.
    typed: BTreeMap<u32, String>,
    /// The tool has just been opened.
    is_new: bool,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl CentreOfMass {
    fn look(&self, session: &Session) -> Looked {
        let now = session.revision();
        let mut looked = self.looked.borrow_mut();
        if let Some((then, found)) = &*looked
            && *then == now
        {
            return Rc::clone(found);
        }
        let found = Rc::new(Found::of(session));
        *looked = Some((now, Rc::clone(&found)));
        found
    }

    /// The box for a mass. What is typed counts from letter to letter, as soon as it is a
    /// mass. Returns whether it is one, or has been left as it was.
    fn mass(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        choice: &Choice,
        object: &Listed,
    ) -> bool {
        let (number, name) = (object.number, &object.name);
        let known = choice.mass(session, object);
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

    fn act(&mut self, session: &mut Session, asked: Option<Asked>) {
        let Some(asked) = asked else {
            return;
        };
        let done = match asked {
            Asked::Include(number, is_in) => model::include(session, number, is_in),
            Asked::Keep => model::keep(session),
            Asked::Remove => model::remove(session),
        };
        self.problem = done.err();
    }
}

impl Plugin for CentreOfMass {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        NAME
    }

    fn about(&self) -> &'static str {
        "Type the mass of two or more objects to see where their centre of mass is and how it \
         moves."
    }

    fn search(&self) -> &'static str {
        "center barycentre barycenter com cog system balance"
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

    fn hint(&self, session: &Session) -> String {
        match &*self.look(session) {
            Err(_) => "Type the mass of each object. The numbers are beside the video.".into(),
            Ok(found) if found.at(session.frame()).is_none() => {
                "No centre of mass in this frame. The reason is beside the video.".into()
            }
            Ok(_) => "Move along the video. The numbers are beside it.".into(),
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        if let Ok(found) = &*self.look(session)
            && model::why_not(session).is_none()
        {
            seen::paint(canvas, session, found);
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let before = session.revision();
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        let choice = match Choice::of(session) {
            Ok(choice) => choice,
            Err(why) => {
                ui.label(why);
                return;
            }
        };
        let asked = panel::objects(ui, session, &choice);
        let numbers = choice.numbers(session);
        let objects = session.objects().iter();
        let objects = objects.filter(|object| numbers.contains(&object.number));
        let mut are_read = true;
        for object in objects.cloned().collect::<Vec<_>>() {
            are_read &= self.mass(ui, session, &choice, &object);
        }
        self.is_new = false;
        self.act(session, asked);
        if are_read {
            match &*self.look(session) {
                Ok(found) => panel::result(ui, session, found),
                Err(why) => {
                    let asked = panel::lacking(ui, why);
                    self.act(session, asked);
                }
            }
        }
        let asked = panel::remove(ui, &choice);
        if asked.is_some() {
            session.settle();
            self.typed.clear();
        }
        self.act(session, asked);
        if session.revision() != before {
            ui.ctx().request_repaint();
        }
    }

    fn graph_lines(&self, session: &Session) -> Vec<GraphLine> {
        let looked = self.look(session);
        let line = looked.as_ref().as_ref().ok().map(|found| GraphLine {
            name: NAME.into(),
            points: found.line(session.kind(), session.way()),
        });
        line.into_iter().collect()
    }

    fn columns(&self, session: &Session) -> Vec<Column> {
        match &*self.look(session) {
            Ok(found) => panel::columns(session, found),
            Err(_) => Vec::new(),
        }
    }
}
