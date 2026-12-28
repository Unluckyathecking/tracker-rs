//! How far the object has gone along its path since its first point.

mod bounce;
mod model;

use super::{Canvas, Plugin};
use crate::model::Session;
use crate::ui::theme::palette;
use crate::ui::{say, unbroken};
use eframe::egui::{RichText, Ui};
use model::{NAME, Settings, Work};
use std::cell::RefCell;
use std::rc::Rc;
use tracker_core::notation::seconds;
use tracker_core::table::Column;

/// What the distances were worked out for: the project, and the object that was chosen.
type For = (u64, u32);

type Found = Rc<Result<Work, String>>;

#[derive(Default)]
pub struct PathTravelled {
    /// Why the last change was not made.
    problem: Option<String>,
    /// Working it all out takes too long to do at every look.
    kept: RefCell<Option<(For, Found)>>,
}

impl PathTravelled {
    fn work(&self, session: &Session) -> Found {
        let now = (session.revision(), session.chosen_object().number);
        let mut kept = self.kept.borrow_mut();
        if let Some((then, work)) = &*kept
            && *then == now
        {
            return Rc::clone(work);
        }
        let work = Rc::new(Work::of(session));
        *kept = Some((now, Rc::clone(&work)));
        work
    }
}

/// The distance at the frame on show and at the end.
fn numbers(ui: &mut Ui, session: &Session, work: &Work) {
    let rows = &session.analysis().rows;
    let told = |k: usize| unbroken(&model::reading(session, work.rows[k]));
    match rows.iter().position(|row| row.frame == session.frame()) {
        Some(k) => {
            ui.label(RichText::new(format!("At {}", seconds(rows[k].state.time, 2))).strong());
            ui.label(format!("Gone since the start: {}", told(k)));
            if rows[k].to_check {
                say(
                    ui,
                    "This place has not been checked. If it is wrong, so is this.",
                    false,
                );
            }
        }
        None => {
            ui.label("There is no point in this frame. Move along the video to one.");
        }
    }
    ui.add_space(6.0);
    if let (Some(last), false) = (rows.last(), work.rows.is_empty()) {
        let time = last.state.time;
        ui.label(RichText::new(format!("Whole path, up to {}", seconds(time, 2))).strong());
        ui.label(told(work.rows.len() - 1));
    }
}

impl Plugin for PathTravelled {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        NAME
    }

    fn about(&self) -> &'static str {
        "See how far the object has gone along its path since the start."
    }

    fn search(&self) -> &'static str {
        "length travelled total odometer curve way arc"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        session
            .needs_still_camera()
            .or_else(|| Settings::of(session).err())
    }

    fn leave(&mut self, _session: &mut Session) {
        self.problem = None;
    }

    fn hint(&self, _session: &Session) -> String {
        "Move along the video to see how far the object has gone.".into()
    }

    /// The start, as that is what the distance counts from.
    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        if !canvas.is_active {
            return;
        }
        let object = &session.project().objects.get(session.chosen_object().place);
        let first = session.analysis().rows.first();
        let mark = first
            .zip(*object)
            .and_then(|(row, object)| object.marks.get(&row.frame));
        if let Some(mark) = mark {
            canvas.label(mark.pixel, "Start");
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let alert = palette(ui).on_alert;
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(alert));
        }
        let work = self.work(session);
        let work = match &*work {
            Ok(work) => work,
            Err(why) => {
                ui.label(why);
                return;
            }
        };
        let doubts = session.analysis().doubts.iter();
        for doubt in doubts.filter(|doubt| doubt.is_warning()) {
            ui.label(RichText::new(doubt.to_string()).color(alert));
        }
        if let Some(doubt) = session.project().distance_doubt() {
            ui.label(RichText::new(doubt).color(alert));
        }
        numbers(ui, session, work);
        for note in &work.notes {
            say(ui, note, true);
        }
        ui.add_space(6.0);
        let before = Settings::of(session).unwrap_or_default().in_table;
        let mut in_table = before;
        ui.checkbox(&mut in_table, "Put it in the table");
        if in_table != before {
            self.problem = Settings::set_in_table(session, in_table).err();
        }
        if session.project().calibration.scale.is_none() {
            say(
                ui,
                "This is in pixels of the video. Set a known length to get a real distance.",
                false,
            );
        }
        if session.has_several() {
            let name = &session.chosen_object().name;
            say(
                ui,
                &format!("This is for {name}. Choose another object to see how far it went."),
                false,
            );
        }
        ui.add_space(6.0);
        for text in model::about(session, work) {
            say(ui, &text, false);
        }
    }

    fn columns(&self, session: &Session) -> Vec<Column> {
        if !Settings::of(session).unwrap_or_default().in_table {
            return Vec::new();
        }
        match &*self.work(session) {
            Ok(work) => model::columns(session, work),
            Err(_) => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
