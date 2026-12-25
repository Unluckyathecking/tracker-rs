//! The box for the known length, with its unit and its button.

use crate::model::Session;
use crate::ui::screen::Screen;
use crate::ui::theme::palette;
use crate::ui::widgets::main_button_if;
use crate::ui::{distance, units};
use eframe::egui::{Id, Key, Margin, Stroke, StrokeKind, TextEdit, Ui, text::CCursorRange};

const UNIT_HINT: &str = "The unit of the number you typed. To see results in another unit, use \
    the menu on the graph.";

/// The box for the known length.
pub fn length(ui: &mut Ui, session: &mut Session, screen: &mut Screen) -> Result<(), String> {
    let before = session.length_text.clone();
    let field = TextEdit::singleline(&mut session.length_text)
        .id_salt("length")
        .hint_text("e.g. 0.3")
        .desired_width(64.0)
        .margin(Margin::symmetric(8, 6));
    let field = ui.add(field).accessible_name("Length");
    if field.changed() {
        session.retyped(&before);
    }
    if std::mem::take(&mut screen.wants_length) {
        field.request_focus();
    }
    if field.gained_focus() {
        screen.replaces_length = true;
    }
    if screen.replaces_length {
        select_all(ui, field.id, &session.length_text);
        // A click moves the cursor until the button is let go.
        screen.replaces_length = ui.input(|i| i.pointer.any_down());
    }
    if field.has_focus() {
        let ring = Stroke::new(2.0, palette(ui).now);
        let around = field.rect.expand(1.0);
        ui.painter()
            .rect_stroke(around, 5.0, ring, StrokeKind::Outside);
    }
    // A unit typed after the number counts, so the menu has to show that one.
    let mut unit = match session.typed_length() {
        Ok((_, typed)) => typed,
        Err(_) => session.length_unit,
    };
    let menu = units::menu(ui, "Unit of length", 58.0, &mut unit);
    if menu.on_hover_text(UNIT_HINT).changed() {
        session.choose_unit(unit);
        // Or the number typed next, or Enter, would go nowhere.
        field.request_focus();
        screen.replaces_length = true;
    }
    let typed = session.typed_length();
    let ready = typed.is_ok();
    let set = main_button_if(ui, ready, "Set length");
    let set = match typed {
        Ok(_) => set.clicked(),
        Err(why) => set.on_disabled_hover_text(why).clicked(),
    };
    let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if entered && !ready {
        field.request_focus();
    }
    if ready && (set || entered) {
        session.set_length();
        return Ok(());
    }
    // Back to the box, which may still need its number.
    screen.wants_length |= distance::ask(ui, session)?;
    Ok(())
}

pub fn select_all(ui: &Ui, field: Id, text: &str) {
    let mut state = TextEdit::load_state(ui.ctx(), field).unwrap_or_default();
    let all = CCursorRange::select_all_str(text);
    state.cursor.set_char_range(Some(all));
    TextEdit::store_state(ui.ctx(), field, state);
}
