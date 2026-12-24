//! The filming speeds side by side, while the length is being set. One click is enough
//! there, where the list takes two.

use super::{Other, SPEEDS, WHY, field, number, refuse};
use crate::model::Session;
use crate::ui::screen::Screen;
use eframe::egui::{
    Align, Align2, Area, Button, Color32, Frame, Id, Key, Layout, Order, Popup, Rect, RichText,
    TextStyle, Ui, vec2,
};

const ASKS: &str = "Slow motion?";

/// The answer that is taken for granted.
const NO: &str = "No";

/// Between one and the next, and inside each of them.
const GAP: f32 = 3.0;
const PADDING: f32 = 4.0;

/// The width of the box for another speed.
const BOX: f32 = 42.0;

/// Returns whether they are there. They are not if that leaves less than `rest`.
pub fn show(ui: &mut Ui, session: &mut Session, screen: &mut Screen, rest: f32) -> bool {
    // With the unit, if there is room for it.
    let fits = |unit: &&str| width(ui, unit) + rest <= ui.available_width();
    let Some(unit) = ["/s", ""].into_iter().find(fits) else {
        return false;
    };
    let size = vec2(width(ui, unit), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_size(size);
        ui.spacing_mut().item_spacing.x = GAP;
        ui.spacing_mut().button_padding.x = PADDING;
        speeds(ui, session, screen, unit);
    });
    true
}

fn width(ui: &Ui, unit: &str) -> f32 {
    let font = TextStyle::Small.resolve(ui.style());
    let text = |text: &str| {
        let line = ui
            .painter()
            .layout_no_wrap(text.into(), font.clone(), Color32::PLACEHOLDER);
        line.size().x.ceil()
    };
    let button = |face: &str| text(face) + 2.0 * PADDING + GAP;
    let speeds: f32 = SPEEDS.iter().map(|speed| button(&face(*speed, unit))).sum();
    text(ASKS) + GAP + button(NO) + speeds + BOX + GAP + text(unit)
}

fn face(speed: f64, unit: &str) -> String {
    format!("{speed:.0}{unit}")
}

fn speeds(ui: &mut Ui, session: &mut Session, screen: &mut Screen, unit: &str) {
    ui.label(RichText::new(ASKS).small()).on_hover_text(WHY);
    let filmed_at = session.project().filmed_at;
    let closes = closes_menu(ui);
    let mut chosen = None;
    let mut choice = |ui: &mut Ui, rate: Option<f64>, face: String, name: String| {
        let face = RichText::new(face).small();
        let button = Button::selectable(filmed_at == rate, face).frame_when_inactive(true);
        let button = ui.add(button).accessible_name(name).on_hover_text(WHY);
        if button.clicked() && !closes {
            chosen = Some(rate);
        }
    };
    choice(ui, None, NO.into(), "Not slow motion".into());
    for speed in SPEEDS {
        let name = format!("Filmed at {speed:.0}/s");
        choice(ui, Some(speed), face(speed, unit), name);
    }
    let is_done = another(ui, session, screen, chosen.is_some());
    if !unit.is_empty() {
        ui.label(RichText::new(unit).small());
    }
    if let Some(rate) = chosen {
        session.set_filmed_at(rate);
        session.settle();
    }
    let is_clicked = chosen.is_some() && ui.input(|i| i.pointer.any_click());
    // Or the length typed next would go nowhere. The box for it starts afresh, so one that
    // is half typed is left alone.
    let is_next = session.is_drafting() && session.length_text.is_empty();
    screen.wants_length |= is_next && (is_done || is_clicked);
}

/// Whether this is a click that closes a menu, such as that of the unit. It is not meant for
/// what lies under it. The menu may be gone by now, so it counts if it was open before.
fn closes_menu(ui: &Ui) -> bool {
    let id = Id::unique("menu over the speeds");
    let is_open = Popup::is_any_open(ui.ctx());
    let was_open = ui.data_mut(|data| {
        let was_open = data.get_temp(id).unwrap_or(false);
        data.insert_temp(id, is_open);
        was_open
    });
    was_open && ui.input(|i| i.pointer.any_click())
}

/// The box for a speed that has no button. Leaving it takes what was typed, so that
/// drawing the line is enough. Returns whether Enter did.
fn another(ui: &mut Ui, session: &mut Session, screen: &mut Screen, is_chosen: bool) -> bool {
    let mut other = screen.speed.take().unwrap_or_else(|| unlisted(session));
    let field = field(ui, &mut other, |text| {
        text.font(TextStyle::Small)
            .hint_text("Other")
            .desired_width(BOX - 2.0 * PADDING)
            .margin(vec2(PADDING, 2.0))
    });
    let field = field.accessible_name("Other speed, in frames a second");
    let is_left = field.lost_focus();
    let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if is_chosen || (is_left && escape) {
        return false;
    }
    let is_taken = is_left && other.take(session);
    // Whoever has gone on to draw the line needs no keyboard here.
    other.wants_keyboard &= enter;
    if let Some(why) = other.refused {
        say_why(ui, field.rect, why);
    }
    if field.has_focus() || other.refused.is_some() {
        screen.speed = Some(other);
    }
    is_taken && enter
}

/// Empty, unless the speed in use has no button.
fn unlisted(session: &Session) -> Other {
    let rate = session.project().filmed_at;
    let rate = rate.filter(|rate| !SPEEDS.contains(rate));
    Other::saying(rate.map_or(String::new(), number))
}

/// Above the box, where it takes no room and no clicks from the video.
fn say_why(ui: &Ui, field: Rect, why: &str) {
    Area::new(Id::unique("why it is no filming speed"))
        .order(Order::Foreground)
        .interactable(false)
        .pivot(Align2::RIGHT_BOTTOM)
        .fixed_pos(field.right_top() - vec2(0.0, 6.0))
        .show(ui.ctx(), |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(250.0);
                refuse(ui, why);
            });
        });
}
