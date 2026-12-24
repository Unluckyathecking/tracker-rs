//! The list that says how fast a slow-motion clip was filmed.

use super::given::{Told, number};
use super::prompt::select_all;
use super::remarks::say;
use super::theme::palette;
use crate::model::Session;
use eframe::egui::{
    Area, Context, Id, Key, Modifiers, Order, Popup, PopupCloseBehavior, Response, Sense, Stroke,
    TextEdit, Ui,
    accesskit::Live,
    containers::menu::{MenuButton, MenuConfig},
    vec2,
};

/// Filming speeds that phones offer.
const SPEEDS: [f64; 4] = [120.0, 240.0, 480.0, 960.0];

const NOT_A_SPEED: &str =
    "This is not a speed, so nothing was set. Type one number from 1 to 100000, such as 240.";

/// The box for a speed that is not in the list, while the list is open.
#[derive(Clone)]
struct Other {
    /// What was in it at first, which is nobody's choice.
    before: String,
    text: String,
    is_refused: bool,
    wants_keyboard: bool,
    /// Whether the next key replaces all of it.
    is_replaced: bool,
}

impl Other {
    fn new(session: &Session) -> Self {
        let project = session.project();
        let rate = project.filmed_at.unwrap_or(project.clip.rate);
        let before = number((rate * 1000.0).round() / 1000.0);
        Self {
            text: before.clone(),
            before,
            is_refused: false,
            wants_keyboard: false,
            is_replaced: false,
        }
    }

    fn is_typed(&self) -> bool {
        self.text != self.before
    }

    /// Use what was typed. If that is no speed, say so and return `false`.
    fn take(&mut self, session: &mut Session) -> bool {
        if !self.is_typed() {
            return true;
        }
        let rate = speed(&self.text);
        if rate.is_some() {
            session.set_filmed_at(rate);
            session.settle();
        }
        self.is_refused = rate.is_none();
        self.wants_keyboard = self.is_refused;
        !self.is_refused
    }

    /// As [`Self::take`] does, but whoever leaves again has read why it was refused.
    fn leave(&mut self, session: &mut Session) -> bool {
        let is_told = self.is_refused;
        self.take(session) || is_told
    }
}

fn speed(text: &str) -> Option<f64> {
    let rate: f64 = text.trim().parse().ok()?;
    (1.0..=100_000.0).contains(&rate).then_some(rate)
}

pub fn button(ui: &mut Ui, session: &mut Session, told: &Told, is_short: bool) {
    let id = Id::unique("another filming speed");
    // It closes from here, as what was typed may need a word first.
    let stay = MenuConfig::new().close_behavior(PopupCloseBehavior::IgnoreClicks);
    let menu = MenuButton::from_button(told.button(is_short)).config(stay);
    let before: Option<Other> = ui.data(|data| data.get_temp(id));
    let was_open = before.is_some();
    let mut other = before.unwrap_or_else(|| Other::new(session));
    let (button, list) = menu.ui(ui, |ui| speeds(ui, session, &mut other));
    let popup = Popup::default_response_id(&button);
    let mut is_open = list.is_some();
    match keep_to_the_list(ui.ctx(), is_open) {
        Some(Outside::Click) if other.leave(session) => Popup::close_id(ui.ctx(), popup),
        // The click has taken the keyboard away from the box.
        Some(_) => other.wants_keyboard |= other.is_refused,
        None => {}
    }
    // The button closes it too, without the mouse.
    if was_open && !is_open && button.clicked() && !other.leave(session) {
        Popup::open_id(ui.ctx(), popup);
        is_open = true;
    }
    ui.data_mut(|data| {
        if is_open {
            data.insert_temp(id, other);
        } else {
            data.remove::<Other>(id);
        }
    });
    told.explain(button, is_short);
}

enum Outside {
    Click,
    /// The rest of a double click, which asks for nothing new.
    Again,
}

/// When the list was last open, and whether a key that it took is still down.
#[derive(Clone, Copy)]
struct Open {
    last: f64,
    is_held: bool,
}

/// Let no click outside the list do anything else, nor a key meant for it. This goes on
/// for a moment once it has closed, for the rest of a double click or of a key that is
/// held. Returns a click outside while it is open.
fn keep_to_the_list(ctx: &Context, is_open: bool) -> Option<Outside> {
    const KEYS: [Key; 2] = [Key::Enter, Key::Escape];
    let id = Id::unique("the filming speeds were open");
    let now = ctx.input(|i| i.time);
    let mut open = if is_open {
        Open {
            last: now,
            is_held: true,
        }
    } else {
        ctx.data(|data| data.get_temp(id))?
    };
    // A dialog in front has its own use for them.
    if open.is_held && ctx.memory(|memory| memory.top_modal_layer().is_none()) {
        for key in KEYS {
            ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        }
    }
    open.is_held &= ctx.input(|i| KEYS.iter().any(|key| i.key_down(*key)));
    ctx.data_mut(|data| data.insert_temp(id, open));
    let double = ctx.options(|options| options.input_options.max_double_click_delay);
    let left = double - (now - open.last);
    if left <= 0.0 {
        return None;
    }
    if !is_open {
        ctx.request_repaint_after_secs(left as f32);
    }
    let click = cover(ctx);
    if !is_open || !click.clicked() {
        None
    } else if click.double_clicked() || click.triple_clicked() {
        Some(Outside::Again)
    } else {
        Some(Outside::Click)
    }
}

/// Over everything but the list.
fn cover(ctx: &Context) -> Response {
    let all = ctx.content_rect();
    let area = Area::new(Id::unique("behind the filming speeds"))
        .order(Order::Middle)
        .fixed_pos(all.min);
    // The keyboard passes it by.
    let sense = Sense::CLICK | Sense::DRAG;
    area.show(ctx, |ui| ui.allocate_rect(all, sense)).inner
}

fn speeds(ui: &mut Ui, session: &mut Session, other: &mut Other) {
    let filmed_at = session.project().filmed_at;
    ui.set_max_width(250.0);
    let why = "If the clip plays in slow motion, times are too long. Say how many frames a second it was filmed at.";
    // Outside the menu's own layout, which stretches the lines.
    ui.vertical(|ui| ui.label(why));
    ui.spacing_mut().button_padding = vec2(8.0, 4.0);
    let mut chosen = None;
    if ui
        .selectable_label(filmed_at.is_none(), "Not slow motion")
        .clicked()
    {
        chosen = Some(None);
    }
    ui.horizontal(|ui| {
        for speed in SPEEDS {
            let is_set = filmed_at == Some(speed);
            if ui.selectable_label(is_set, format!("{speed:.0}")).clicked() {
                chosen = Some(Some(speed));
            }
        }
    });
    if let Some(speed) = chosen {
        session.set_filmed_at(speed);
        session.settle();
        ui.close();
        return;
    }
    if another(ui, other) && other.take(session) {
        ui.close();
    }
    if other.is_refused {
        ui.vertical(|ui| {
            let why = say(ui, NOT_A_SPEED, true);
            // A screen reader reads it out.
            ui.ctx()
                .accesskit_node_builder(why.id, |node| node.set_live(Live::Assertive));
        });
    }
}

/// Returns whether the keyboard has finished with the box.
fn another(ui: &mut Ui, other: &mut Other) -> bool {
    let row = ui.horizontal(|ui| {
        let edge = Stroke::new(1.0, palette(ui).line);
        ui.visuals_mut().widgets.inactive.bg_stroke = edge;
        let label = ui.label("Other");
        let field = TextEdit::singleline(&mut other.text)
            .desired_width(64.0)
            .char_limit(40);
        let field = ui.add(field).labelled_by(label.id);
        ui.label("a second");
        field
    });
    let field = row.inner;
    if std::mem::take(&mut other.wants_keyboard) {
        field.request_focus();
    }
    if field.gained_focus() {
        other.is_replaced = true;
    }
    if other.is_replaced {
        select_all(ui, field.id, &other.text);
        // A click moves the cursor until the button is let go.
        other.is_replaced = ui.input(|i| i.pointer.any_down());
    }
    if field.changed() {
        other.is_refused = false;
    }
    let (enter, tab) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Tab)));
    field.lost_focus() && (enter || (tab && other.is_typed()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_speed_is_one_number() {
        for (text, rate) in [("240", 240.0), (" 29.97 ", 29.97), ("1", 1.0)] {
            assert_eq!(speed(text), Some(rate));
        }
        for text in [
            "", "fast", "24 30", "1 000", "29,97", "0", "-240", "inf", "NaN",
        ] {
            assert_eq!(speed(text), None, "{text}");
        }
    }
}
