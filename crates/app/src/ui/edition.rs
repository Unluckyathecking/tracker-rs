//! Says whether the picture on show is the video's own, while a tool has effects on it.

use super::screen::Screen;
use super::theme::{is_short, palette};
use super::widgets::fits;
use crate::model::{Edition, Session};
use eframe::egui::containers::menu::MenuButton;
use eframe::egui::{
    Align, Button, Context, Frame, Key, Label, Layout, Margin, Modifiers, Panel, RichText, Ui,
};
use eframe::egui::{TextStyle, vec2};

/// The key that changes between the two.
pub const KEY: Key = Key::O;

/// For little room, for more, and in full.
struct Words {
    least: &'static str,
    brief: &'static str,
    full: &'static str,
    /// Whether it stands out.
    is_marked: bool,
}

/// It goes by what is really on the screen, and not by what was asked for.
fn words(session: &Session, screen: &Screen) -> Words {
    let (least, brief, full, is_marked) = match screen.edition() {
        _ if screen.is_slow() => (
            "Changing…",
            "Changing the picture…",
            "Changing the picture. Until that is done, the one before stays.",
            true,
        ),
        Edition::Changed(_) => (
            "Changed",
            "Changed picture",
            "Changed picture. Tracking uses the original.",
            true,
        ),
        Edition::WithGaps(_) => (
            "Changed",
            "Changed, with frames missing",
            "Changed picture, without earlier frames that cannot be read. Tracking uses the original.",
            true,
        ),
        Edition::Refused => (
            "Not changed",
            "Original: change failed",
            "Original picture, as this one could not be changed.",
            true,
        ),
        Edition::Original if session.is_following() => (
            "Original",
            "Original picture",
            "Original picture, as tracking uses that.",
            false,
        ),
        Edition::Original if session.needs_original() => (
            "Original",
            "Original picture",
            "Original picture, to check what tracking saw.",
            false,
        ),
        Edition::Original => (
            "Original",
            "Original picture",
            "Original picture. The changes are kept.",
            false,
        ),
    };
    Words {
        least,
        brief,
        full,
        is_marked,
    }
}

/// A row above the video. It stays while the original is on show, or the video would move
/// under the pointer.
pub fn bar(ui: &mut Ui, session: &mut Session, screen: &Screen) {
    if session.effects().is_empty() {
        return;
    }
    let p = palette(ui);
    let Words {
        least,
        brief,
        full,
        is_marked,
    } = words(session, screen);
    let (fill, ink) = if is_marked {
        (p.alert, p.on_alert)
    } else {
        (p.card, p.ink)
    };
    let margin = if is_short(ui) {
        Margin::symmetric(6, 1)
    } else {
        Margin::symmetric(12, 4)
    };
    Panel::top("changed picture")
        .frame(Frame::new().fill(fill).inner_margin(margin))
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if is_short(ui) {
                    ui.spacing_mut().button_padding = vec2(4.0, 1.0);
                }
                switch(ui, session);
                careful(ui, session);
                let font = TextStyle::Small.resolve(ui.style());
                let room = ui.available_width();
                let has_room = |text: &&str| fits(ui, text, font.clone(), room);
                let text = [full, brief].into_iter().find(has_room).unwrap_or(least);
                let text = RichText::new(text).small().strong().color(ink);
                let label = ui.add(Label::new(text).truncate());
                label.on_hover_text(full).accessible_name(full);
            });
        });
}

/// One press for the original, and one to go back.
fn switch(ui: &mut Ui, session: &mut Session) {
    let is_original = session.sees_original();
    let name = if is_original {
        "Show changed"
    } else {
        "Show original"
    };
    let button = ui.add_enabled(!session.needs_original(), Button::new(name));
    let button = button.on_hover_text(format!("Key: {}", KEY.name()));
    let button = button.on_disabled_hover_text("Tracking uses the original.");
    if button.clicked() {
        session.see_original(!is_original);
    }
}

/// What to know before trusting a place marked on such a picture.
fn careful(ui: &mut Ui, session: &Session) {
    let effects = session.effects().iter();
    let cautions: Vec<&String> = effects.flat_map(|effect| &effect.cautions).collect();
    if cautions.is_empty() {
        return;
    }
    let button = Button::new("Careful");
    MenuButton::from_button(button).ui(ui, |ui| {
        ui.set_max_width(260.0);
        // A menu stretches its lines to the full width.
        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
            ui.label("If you mark points on the changed picture:");
            for caution in cautions {
                let text = RichText::new(caution.as_str()).color(palette(ui).on_alert);
                ui.add(Label::new(text).wrap());
            }
        });
    });
}

/// Nobody has to look for the button.
pub fn on_key(ctx: &Context, session: &mut Session) {
    let is_pressed = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, KEY));
    if is_pressed && !session.effects().is_empty() && !session.needs_original() {
        session.see_original(!session.sees_original());
    }
}
