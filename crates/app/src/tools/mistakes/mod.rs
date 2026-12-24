//! Questions about mistakes that are often made in filming and measuring.
//!
//! Some good clips look just like a mistake, so each question can be answered with
//! "it is right" and is then not asked again. Nothing is changed for the user, and the
//! words never say what a result should be.

mod model;

use super::Plugin;
use crate::model::{Session, Step};
use crate::ui::theme::palette;
use eframe::egui::{RichText, Ui};
use model::Checked;
use tracker_core::advice::{Fix, Note};

/// Shown whether there are questions or not, as none is no proof of a good clip.
const LIMITS: &str = "Only some mistakes show in the points, and even those are missed at times. \
                      So no question here does not mean that nothing is wrong.";

#[derive(Default)]
pub struct Mistakes {
    /// Everything to ask about in the project as it is, answered or not.
    questions: Vec<Note>,
    /// Why the last answer was not kept.
    problem: Option<String>,
}

impl Mistakes {
    /// What the user has not answered yet.
    fn open(&self, session: &Session) -> Vec<Note> {
        let checked = Checked::of(session).unwrap_or_default();
        let all = self.questions.iter();
        all.filter(|note| !checked.covers(session, note.fix))
            .cloned()
            .collect()
    }

    fn ask(&mut self, ui: &mut Ui, session: &mut Session, note: &Note) {
        ui.label(&note.text);
        ui.label(RichText::new(place(note.fix)).color(palette(ui).weak));
        ui.horizontal_wrapped(|ui| {
            if note.fix == Fix::CheckScale && ui.button("Go to the length").clicked() {
                session.go_to(Step::Length);
            }
            if ui.button(it_is_right(note.fix)).clicked() {
                self.problem = Checked::answer(session, note.fix).err();
            }
        });
        ui.add_space(12.0);
    }
}

/// Where to look at it and change it.
fn place(fix: Fix) -> &'static str {
    match fix {
        Fix::CheckScale => "To change it, go to the length and type it again.",
        Fix::CheckFilmedAt => "To set the speed, use \"Slow motion?\" below the video.",
        Fix::CheckAxes => "To turn the axes, press Done and drag the end of the x axis.",
    }
}

/// The answer that changes nothing.
fn it_is_right(fix: Fix) -> &'static str {
    match fix {
        Fix::CheckScale => "The length is right",
        Fix::CheckFilmedAt => "It was not slow motion",
        Fix::CheckAxes => "The axes are right",
    }
}

impl Plugin for Mistakes {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Common mistakes"
    }

    fn about(&self) -> &'static str {
        "Questions about mistakes that are often made with a camera or a scale."
    }

    fn search(&self) -> &'static str {
        "check help problem wrong unit slow motion tilt level"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        Checked::of(session).err()
    }

    fn leave(&mut self, _session: &mut Session) {
        self.problem = None;
    }

    fn hint(&self, _session: &Session) -> String {
        "Answer a question here, or go and change what it is about.".into()
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        let open = self.open(session);
        if open.is_empty() {
            ui.label("There is nothing to ask about these points.");
            ui.add_space(12.0);
        }
        for note in &open {
            self.ask(ui, session, note);
        }
        let has_answers = Checked::of(session).is_ok_and(|checked| checked.has_answers());
        if has_answers && ui.button("Forget my answers").clicked() {
            self.problem = Checked::forget(session).err();
        }
        ui.label(LIMITS);
    }

    fn remarks(&mut self, session: &Session) -> Vec<String> {
        self.questions = model::questions(session);
        let remark = |note: Note| {
            let (text, name) = (note.text, self.name());
            format!("{text} You can answer this in Tools, under \"{name}\".")
        };
        self.open(session).into_iter().map(remark).collect()
    }
}
