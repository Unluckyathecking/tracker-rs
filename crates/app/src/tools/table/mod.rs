//! The data table: the numbers of the saved table, beside the video.

mod edits;
mod grid;
mod head;
mod keys;
mod model;
#[cfg(test)]
mod tests;

use super::Plugin;
use crate::model::Session;
use crate::ui::is_covered;
use crate::ui::theme::{is_short, is_small, palette};
use edits::{Done, Edits};
use eframe::egui::containers::menu::{MenuButton, MenuConfig};
use eframe::egui::{
    Button, InputState, Label, PopupCloseBehavior, RichText, ScrollArea, TextStyle, Ui,
};
use model::{Choices, View};
use std::rc::Rc;
use tracker_core::table::Decimal;

/// The width that the buttons need at their usual size, with many rows to copy.
const ROOMY: f32 = 370.0;

#[derive(Default)]
pub struct DataTable {
    choices: Choices,
    /// How wide the columns of a view have to be.
    widths: Option<(Rc<View>, Vec<f32>)>,
    /// The frame that was last scrolled to.
    followed: Option<usize>,
    /// The rows were put in another order, so show the first.
    to_top: bool,
    /// What the student wrote has just changed, so show its column.
    to_note: bool,
    edits: Edits,
    /// Whether one of its menus is open.
    has_menu: bool,
    /// The keyboard is to go to the rows, as it does when the table has just been opened.
    is_new: bool,
    /// Whether all the notes show, if the student has said so.
    has_notes: Option<bool>,
}

impl DataTable {
    fn widths(&mut self, ui: &Ui, view: &Rc<View>) -> Vec<f32> {
        if let Some((of, widths)) = &self.widths
            && Rc::ptr_eq(of, view)
        {
            return widths.clone();
        }
        let widths = grid::widths(ui, view);
        self.widths = Some((view.clone(), widths.clone()));
        self.followed = None;
        widths
    }

    /// Its buttons, on one line.
    fn bar(&mut self, ui: &mut Ui, session: &mut Session, view: &View) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if is_short(ui) || ui.available_width() < ROOMY {
                // On two lines they would hide a row, and the rows would move under the
                // pointer once some are chosen.
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.spacing_mut().button_padding.x = if is_small(ui) { 3.0 } else { 4.0 };
                let style = ui.style_mut();
                if let Some(font) = style.text_styles.get_mut(&TextStyle::Button) {
                    font.size = 12.0;
                }
            }
            // Several can be ticked before it closes.
            let stays = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
            let menu = MenuButton::new("Columns").config(stays);
            let (_, columns) = menu.ui(ui, |ui| self.columns(ui, view));
            let name = match self.choices.count() {
                0 | 1 => "Copy all".into(),
                rows => format!("Copy {rows} rows"),
            };
            // There is no room for more words in the smallest window.
            let face = match is_small(ui) {
                true => name.trim_end_matches(" rows"),
                false => &name,
            };
            let (button, copying) = MenuButton::new(face).ui(ui, |ui| self.copying(ui, view));
            let button = button.accessible_name(&name);
            button.on_hover_text("For a spreadsheet, with every digit.");
            let is_open = self.shows_notes(ui);
            let button = Button::selectable(is_open, "Notes").frame_when_inactive(true);
            if ui.add(button).clicked() {
                self.has_notes = Some(!is_open);
            }
            let edit = MenuButton::new("Edit");
            let (button, editing) = edit.ui(ui, |ui| {
                // Only now, as it takes a look at every point.
                let frames = self.choices.frames(view, session.frame());
                self.edits.menu(ui, session, frames);
            });
            button.on_hover_text("Write a note, or change the points you chose.");
            let is_open = columns.is_some() || copying.is_some() || editing.is_some();
            // Once it closes, the keys are for the rows again.
            self.is_new |= std::mem::replace(&mut self.has_menu, is_open) && !is_open;
        });
    }

    /// The questions and forms of the "Edit" menu.
    fn edit(&mut self, ui: &Ui, session: &mut Session) {
        let Some(done) = self.edits.show(ui.ctx(), session) else {
            return;
        };
        // The keys are for the rows again.
        self.is_new = true;
        match done {
            Done::Nothing => {}
            Done::Note => self.to_note = true,
            Done::Points(frames) => {
                // They are likely to be wanted for the next change too.
                let view = self.choices.view(session);
                self.choices.choose_frames(&view, &frames);
            }
        }
    }

    fn columns(&mut self, ui: &mut Ui, view: &View) {
        let height = 0.6 * ui.ctx().content_rect().height();
        let list = ScrollArea::vertical().max_height(height);
        list.min_scrolled_height(height).show(ui, |ui| {
            let about = "This is for the window and for what you copy. A saved table has all.";
            ui.label(RichText::new(about).small().weak());
            if ui.button("Show all columns").clicked() {
                self.choices.show_all();
            }
            for choice in &view.choices {
                let mut on = choice.is_shown;
                if ui.checkbox(&mut on, &choice.label).changed() {
                    self.choices.show_column(&choice.name, on);
                }
            }
        });
    }

    fn copying(&mut self, ui: &mut Ui, view: &View) {
        for (words, decimal) in [
            ("With points, as in 9.81", Decimal::Point),
            ("With commas, as in 9,81", Decimal::Comma),
        ] {
            if ui.button(words).clicked() {
                self.copy(ui, view, Some(decimal));
            }
        }
    }

    fn copy(&mut self, ui: &Ui, view: &View, decimal: Option<Decimal>) {
        ui.ctx().copy_text(self.choices.copy(view, decimal));
    }

    fn shows_notes(&self, ui: &Ui) -> bool {
        self.has_notes.unwrap_or(!is_short(ui))
    }

    /// The notes of the saved table, after what only the graph would warn of, as this stands
    /// in its place. Warnings always show, and so does what the uncertainties leave out.
    fn notes(&self, ui: &mut Ui, session: &Session, view: &View, room: f32) {
        let ink = palette(ui);
        let is_warning = |note: &&String| note.starts_with("Warning: ");
        let say = |ui: &mut Ui, note: &str, is_warning: bool| {
            let ink = if is_warning { ink.on_alert } else { ink.ink };
            ui.add(Label::new(RichText::new(note).small().color(ink)).wrap());
        };
        let all = view.sheet.notes();
        let mut warnings = session.warnings();
        warnings.retain(|told| !all.iter().any(|note| note.contains(told.as_str())));
        let is_open = self.shows_notes(ui);
        // Enough for four lines in the smallest window, as less would cut the last one.
        let height = if is_open { 0.4 } else { 0.3 } * room;
        ScrollArea::vertical()
            .id_salt("notes on the table")
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if let Some(told) = self.edits.told(session) {
                    say(ui, told, false);
                }
                for told in &warnings {
                    say(ui, told, true);
                }
                if is_open {
                    for note in all {
                        say(ui, note, is_warning(&note));
                    }
                    say(
                        ui,
                        "Numbers are rounded here. Copy or save them for every digit.",
                        false,
                    );
                    return;
                }
                for note in all.iter().filter(is_warning) {
                    say(ui, note, true);
                }
                let left_out = &session.analysis().not_covered;
                if !left_out.is_empty() {
                    say(ui, left_out, false);
                }
            });
    }
}

impl Plugin for DataTable {
    /// It saves nothing.
    fn key(&self) -> &'static str {
        "table"
    }

    fn name(&self) -> &'static str {
        "Data table"
    }

    fn about(&self) -> &'static str {
        "See the numbers of every point, beside the video."
    }

    fn search(&self) -> &'static str {
        "values rows columns results spreadsheet copy sort list points"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        let mut objects = session.project().objects.iter();
        let is_empty = objects.all(|object| object.marks.is_empty());
        is_empty.then(|| "There are no points yet. Track or mark an object first.".into())
    }

    fn enter(&mut self, _session: &mut Session) {
        self.is_new = true;
        self.followed = None;
    }

    fn leave(&mut self, _session: &mut Session) {
        self.choices.choose_none();
        self.edits = Edits::default();
    }

    fn hint(&self, _session: &Session) -> String {
        "Click a row to see that moment. Click a heading to sort.".into()
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        // The panel can scroll, but the rows do that by themselves here.
        let top = ui.cursor().top();
        let bottom = ui.clip_rect().bottom();
        let view = self.choices.view(session);
        self.bar(ui, session, &view);
        let place = ui.clip_rect();
        let is_here = |i: &InputState| {
            i.pointer
                .interact_pos()
                .is_some_and(|at| place.contains(at))
        };
        self.is_new |= ui.input(|i| i.pointer.any_click() && is_here(i)) && !is_covered(ui.ctx());
        self.edit(ui, session);
        self.notes(ui, session, &view, bottom - top);
        // The buttons may have changed it.
        let view = self.choices.view(session);
        if view.rows() == 0 {
            let why = session.problem().unwrap_or("There are no points yet.");
            ui.label(why);
            return;
        }
        let widths = self.widths(ui, &view);
        let height = (bottom - ui.cursor().top()).max(80.0);
        grid::show(ui, session, self, &view, &widths, height);
    }
}
