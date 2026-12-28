//! Change the picture: filters that make an object easier to see and to mark by hand.

mod model;
mod settings;

use super::Plugin;
use crate::model::{Effect, Session};
use crate::ui::theme::palette;
use crate::ui::{is_meant, say};
use eframe::egui::containers::menu::MenuButton;
use eframe::egui::{Button, RichText, Ui};
use model::{Change, Changes};

/// What it does not change.
const ONLY_SEEN: &str = "This changes only what you see. Tracking and saved videos use the original. Points that you mark by hand go where you click on the changed picture.";

#[derive(Default)]
pub struct ChangePicture {
    /// Why the last change was not made.
    problem: Option<String>,
    /// The button that gets the keyboard next, as its filter has moved: its place, and
    /// whether it moves the filter earlier.
    goes_to: Option<(usize, bool)>,
}

impl ChangePicture {
    fn note(&mut self, done: Result<(), String>) {
        self.problem = done.err();
    }

    fn add(&mut self, ui: &mut Ui, session: &mut Session) {
        MenuButton::from_button(Button::new("Add a filter")).ui(ui, |ui| {
            for filter in settings::beginnings(session) {
                let (name, about) = settings::words(&filter);
                if ui.button(name).on_hover_text(about).clicked() {
                    self.note(Changes::add(session, filter));
                    // Enter does not close it by itself.
                    ui.close();
                }
            }
        });
    }

    /// The buttons that change the list and not the filter.
    fn place(&mut self, ui: &mut Ui, session: &mut Session, at: usize, count: usize, name: &str) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (word, is_earlier) in [("Earlier", true), ("Later", false)] {
                let to = if is_earlier {
                    at.checked_sub(1)
                } else {
                    Some(at + 1).filter(|to| *to < count)
                };
                let button = ui.add_enabled(to.is_some(), Button::new(word).small());
                if self.goes_to == Some((at, is_earlier)) {
                    button.request_focus();
                    self.goes_to = None;
                }
                let button = button.accessible_name(format!("{word}: {name}"));
                if let Some(to) = to.filter(|_| button.clicked()) {
                    self.note(Changes::swap(session, at, to));
                    // At the end of the list that button is greyed out.
                    let is_last = if is_earlier { to == 0 } else { to + 1 == count };
                    self.goes_to = Some((to, is_earlier != is_last));
                }
            }
            let button = ui.add(Button::new("Remove").small());
            if is_meant(&button.accessible_name(format!("Remove: {name}"))) {
                self.note(Changes::remove(session, at));
            }
        });
    }

    fn filter(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        (at, change): (usize, Change),
        count: usize,
        caution: Option<&str>,
    ) {
        let (name, about) = settings::words(&change.filter);
        let name = format!("{}. {name}", at + 1);
        let mut is_on = change.is_on;
        let tick = ui.checkbox(&mut is_on, RichText::new(&name).strong());
        if tick.on_hover_text(about).changed() {
            self.note(Changes::turn(session, at, is_on));
        }
        if let Some(caution) = caution {
            say(ui, caution, true);
        }
        if change.is_on {
            let mut filter = change.filter.clone();
            let done = settings::show(ui, session, at + 1, &mut filter);
            let mut refused = None;
            if filter != change.filter {
                refused = Changes::adjust(session, at, filter).err();
                self.problem.clone_from(&refused);
            }
            if let Some(wrong) = done.typed {
                self.problem = wrong.or(refused);
            }
            if done.is_over {
                session.settle();
            }
        }
        self.place(ui, session, at, count, &name);
    }
}

impl Plugin for ChangePicture {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Change the picture"
    }

    fn about(&self) -> &'static str {
        "See a dim or pale object better, to mark it by hand."
    }

    fn search(&self) -> &'static str {
        "filters brightness contrast dark dim light grey gray negative invert shadows highlights \
         background subtract noise trails ghost strobe deinterlace interlaced stripes"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        Changes::of(session).err()
    }

    fn enter(&mut self, session: &mut Session) {
        // Whoever comes to change it wants to see what that does.
        session.see_original(false);
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn hint(&self, session: &Session) -> String {
        let is_empty = Changes::of(session).is_ok_and(|changes| changes.all.is_empty());
        if is_empty {
            "Add a filter, and see what it does to the picture.".into()
        } else {
            "Change the settings until you can see the object well.".into()
        }
    }

    fn effect(&self, session: &Session) -> Option<Effect> {
        Changes::effect(session)
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        self.add(ui, session);
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        let changes = Changes::of(session).unwrap_or_default();
        if changes.all.is_empty() {
            ui.label("There are no filters yet.");
        }
        let (cautions, count) = (changes.cautions(session), changes.all.len());
        for (change, caution) in changes.all.into_iter().enumerate().zip(cautions) {
            ui.add_space(8.0);
            self.filter(ui, session, change, count, caution);
        }
        ui.add_space(8.0);
        if count > 1 {
            say(ui, "The first filter works first.", false);
        }
        say(ui, ONLY_SEEN, false);
    }
}
