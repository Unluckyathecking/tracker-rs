//! A box that is taken with Enter, or on leaving it.

use eframe::egui::text::CCursorRange;
use eframe::egui::{Id, Key, Response, TextEdit, Ui};

#[derive(Default)]
pub struct Field {
    /// What is being typed. Until then the box shows what there is.
    draft: Option<String>,
}

impl Field {
    /// `now` is what there is. Returns what was typed instead, once. Nothing comes of
    /// it if the box is left with Escape or as it was.
    pub fn show(&mut self, ui: &mut Ui, name: &str, now: &str) -> Option<String> {
        let mut text = self.draft.clone().unwrap_or_else(|| now.into());
        let field = add(ui, &mut text, name);
        // Or typing 30 where there is a 0 would make it 300.
        if field.gained_focus() || (field.clicked() && self.draft.is_none()) {
            select_all(ui, &field, &text);
        }
        // Otherwise the click that leaves it would come first, and Undo would undo
        // something else.
        let is_left = !field.contains_pointer() && ui.input(|i| i.pointer.any_pressed());
        if field.has_focus() && is_left {
            field.surrender_focus();
        }
        if field.changed() {
            self.draft = Some(text);
        }
        if !field.lost_focus() {
            return None;
        }
        let typed = self.draft.take().filter(|typed| typed.trim() != now);
        typed.filter(|_| !ui.input(|i| i.key_pressed(Key::Escape)))
    }
}

/// What is typed next takes the place of all of it.
fn select_all(ui: &Ui, field: &Response, text: &str) {
    if let Some(mut state) = TextEdit::load_state(ui.ctx(), field.id) {
        let all = CCursorRange::select_all_str(text);
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), field.id);
    }
}

/// A short box for a number, with a name for screen readers.
pub fn add(ui: &mut Ui, text: &mut String, name: &str) -> Response {
    // The keyboard stays in it whatever comes and goes above it.
    let id = Id::unique(("axes", name));
    let field = TextEdit::singleline(text).id(id).desired_width(64.0);
    let field = ui.add(field).accessible_name(name);
    in_sight(field)
}

/// The keyboard can reach what has been scrolled away.
pub fn in_sight(response: Response) -> Response {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}
