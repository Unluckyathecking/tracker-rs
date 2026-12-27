//! Saying how fast a slow-motion clip was filmed: a list, or while the length is being set
//! the speeds themselves.

mod row;

pub use row::show as beside_tape;

use super::given::{Told, number};
use super::prompt::select_all;
use super::remarks::say;
use super::screen::Screen;
use super::theme::palette;
use crate::model::Session;
use eframe::egui::{
    Align2, Area, Context, Event, Frame, Id, Key, Modifiers, Order, PointerButton, Popup,
    PopupCloseBehavior, Rect, Response, Sense, Stroke, TextEdit, Ui,
    accesskit::Live,
    containers::menu::{MenuButton, MenuConfig},
    vec2,
};
use tracker_core::notation::typed;

/// Filming speeds that phones offer.
const SPEEDS: [f64; 4] = [120.0, 240.0, 480.0, 960.0];

const WHY: &str = "If the clip plays in slow motion, times are too long. Say how many frames a second it was filmed at.";

const NOT_A_SPEED: &str =
    "This is not a speed, so nothing was set. Type one number from 1 to 100000, such as 240.";
const TWO_MEANINGS: &str = "A comma before three digits can mean two things, so nothing was set. Use a point for the decimals, as in 29.97.";

/// The box for a speed that is not in the list, while it is in use.
#[derive(Clone)]
pub struct Other {
    /// What was in it at first, which is nobody's choice.
    before: String,
    text: String,
    /// Why it could not be used.
    refused: Option<&'static str>,
    wants_keyboard: bool,
    /// Whether the next key replaces all of it.
    is_replaced: bool,
}

impl Other {
    fn new(session: &Session) -> Self {
        let project = session.project();
        let rate = project.filmed_at.unwrap_or(project.clip.rate);
        Self::saying(number((rate * 1000.0).round() / 1000.0))
    }

    fn saying(before: String) -> Self {
        Self {
            text: before.clone(),
            before,
            refused: None,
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
        match speed(&self.text) {
            Ok(rate) => {
                session.set_filmed_at(Some(rate));
                session.settle();
                self.refused = None;
            }
            Err(why) => self.refused = Some(why),
        }
        self.wants_keyboard = self.refused.is_some();
        !self.wants_keyboard
    }

    /// As [`Self::take`] does, but whoever leaves again has read why it was refused.
    fn leave(&mut self, session: &mut Session) -> bool {
        let is_told = self.refused.is_some();
        self.take(session) || is_told
    }
}

/// A decimal comma does as well as a point, but "1,000" may be a thousand.
fn speed(text: &str) -> Result<f64, &'static str> {
    let text = &*typed(text.trim()).map_err(|_| TWO_MEANINGS)?;
    let after = text.split_once(',').map(|(_, after)| after);
    if after.is_some_and(|after| after.len() == 3 && after.parse::<u32>().is_ok()) {
        return Err(TWO_MEANINGS);
    }
    let rate: f64 = text.replace(',', ".").parse().map_err(|_| NOT_A_SPEED)?;
    let is_sensible = (1.0..=100_000.0).contains(&rate);
    is_sensible.then_some(rate).ok_or(NOT_A_SPEED)
}

/// The button for the list. What was typed beside the tape and not yet taken comes first:
/// if that is no speed, the list opens to say so.
pub fn button(
    ui: &mut Ui,
    session: &mut Session,
    screen: &mut Screen,
    told: &Told,
    is_short: bool,
) {
    let speed = session.project().filmed_at;
    let typed = screen.speed.take();
    let refused = typed.and_then(|mut other| (!other.take(session)).then_some(other));
    let id = Id::unique("another filming speed");
    // It closes from here, as what was typed may need a word first.
    let stay = MenuConfig::new().close_behavior(PopupCloseBehavior::IgnoreClicks);
    let menu = MenuButton::from_button(told.button(is_short)).config(stay);
    let before: Option<Other> = ui.data(|data| data.get_temp(id));
    let was_open = before.is_some();
    let is_refused = refused.is_some();
    let before = refused.or(before);
    let mut other = before.unwrap_or_else(|| Other::new(session));
    let (button, list) = menu.ui(ui, |ui| speeds(ui, session, &mut other));
    let popup = Popup::default_response_id(&button);
    let mut is_open = list.is_some();
    match keep_to_the_list(ui.ctx(), is_open) {
        Some(Outside::Click) if other.leave(session) => Popup::close_id(ui.ctx(), popup),
        // The click has taken the keyboard away from the box.
        Some(_) => other.wants_keyboard |= other.refused.is_some(),
        None => {}
    }
    // The button closes it too, without the mouse.
    let is_stuck = was_open && !is_open && button.clicked() && !other.leave(session);
    if is_refused || is_stuck {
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
    let is_new = is_new(ui, session, screen, speed);
    if let Some(doubt) = session.speed_doubt().filter(|_| is_new && !is_open) {
        above(ui, button.rect, |ui| tell(ui, doubt, false));
    }
    told.explain(button, is_short);
}

/// Whether the speed has been set, here, since the last press of the mouse. It was `before`
/// ahead of this frame.
fn is_new(ui: &Ui, session: &Session, screen: &mut Screen, before: Option<f64>) -> bool {
    screen.is_speed_new &= !ui.input(|i| i.pointer.any_pressed());
    screen.is_speed_new |= session.project().filmed_at != before;
    screen.is_speed_new
}

/// Above what it is about, where it takes no room and no clicks from the video.
fn above(ui: &Ui, place: Rect, add: impl FnOnce(&mut Ui)) {
    Area::new(Id::unique("about the filming speed"))
        .order(Order::Foreground)
        .interactable(false)
        .pivot(Align2::RIGHT_BOTTOM)
        .fixed_pos(place.right_top() - vec2(0.0, 6.0))
        .show(ui.ctx(), |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_max_width(250.0);
                add(ui);
            });
        });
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
        return None;
    }
    let count = match (click.triple_clicked(), click.double_clicked()) {
        (true, _) => 3,
        (_, true) => 2,
        _ => 1,
    };
    // On a slow computer both clicks can come in one frame, and are new then.
    let is_new = ctx.input(|i| i.events.iter().filter(|e| is_release(e)).count()) >= count;
    Some(if is_new {
        Outside::Click
    } else {
        Outside::Again
    })
}

fn is_release(event: &Event) -> bool {
    matches!(
        event,
        Event::PointerButton {
            pressed: false,
            button: PointerButton::Primary,
            ..
        }
    )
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
    // Outside the menu's own layout, which stretches the lines.
    ui.vertical(|ui| ui.label(WHY));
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
    if let Some(why) = other.refused {
        ui.vertical(|ui| tell(ui, why, true));
    } else if let Some(doubt) = session.speed_doubt().filter(|_| !other.is_typed()) {
        ui.vertical(|ui| tell(ui, doubt, false));
    }
}

fn tell(ui: &mut Ui, text: &str, is_refusal: bool) {
    let said = say(ui, text, is_refusal);
    // A screen reader reads it out.
    let live = if is_refusal {
        Live::Assertive
    } else {
        Live::Polite
    };
    ui.ctx()
        .accesskit_node_builder(said.id, |node| node.set_live(live));
}

/// Returns whether the keyboard has finished with the box.
fn another(ui: &mut Ui, other: &mut Other) -> bool {
    let row = ui.horizontal(|ui| {
        let label = ui.label("Other");
        let field = field(ui, other, |text| text.desired_width(64.0));
        ui.label("a second");
        field.labelled_by(label.id)
    });
    let field = row.inner;
    let (enter, tab, shift) = ui.input(|i| {
        let pressed = |key| i.key_pressed(key);
        (pressed(Key::Enter), pressed(Key::Tab), i.modifiers.shift)
    });
    // It is the last in the list, so Tab leaves that too.
    field.lost_focus() && (enter || (tab && (other.is_typed() || !shift)))
}

fn field(
    ui: &mut Ui,
    other: &mut Other,
    looks: impl for<'t> FnOnce(TextEdit<'t>) -> TextEdit<'t>,
) -> Response {
    let edge = Stroke::new(1.0, palette(ui).line);
    ui.visuals_mut().widgets.inactive.bg_stroke = edge;
    let text = TextEdit::singleline(&mut other.text);
    let field = ui.add(looks(text));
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
        other.refused = None;
    }
    field
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_speed_is_one_number() {
        for (text, rate) in [
            ("240", 240.0),
            (" 29.97 ", 29.97),
            ("29,97", 29.97),
            ("239,8", 239.8),
            ("59,9401", 59.9401),
            ("1", 1.0),
        ] {
            assert_eq!(speed(text), Ok(rate));
        }
        for text in ["1,000", "29,970", "240,000", " 1,000 "] {
            assert_eq!(speed(text), Err(TWO_MEANINGS), "{text}");
        }
        for text in [
            "", "fast", "24 30", "1 000", "1,000.5", "1,2,3", "0", "-240", "inf", "NaN",
        ] {
            assert_eq!(speed(text), Err(NOT_A_SPEED), "{text}");
        }
    }
}
