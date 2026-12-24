//! How the clip plays, the time and number of the frame on show, and going to
//! another by typing it or with the wheel.

use super::screen::Screen;
use super::signs::Sign;
use super::theme::palette;
use super::trim;
use super::widgets::paint_sign;
use crate::model::{Session, Speed};
use eframe::egui::{
    Button, Color32, Event, Id, Key, Label, Modifiers, MouseWheelUnit, Rect, Response, RichText,
    Role, Sense, Stroke, StrokeKind, TextEdit, TextStyle, Ui, WidgetInfo,
    containers::menu::MenuButton, vec2,
};

const MENU: &str = "Speed, loop, start and end";

/// No frame number or time is longer.
const LONGEST: usize = 24;

/// How far fingers move on a trackpad for each frame, in points.
const SWIPE: f32 = 16.0;

/// One small menu, so that the row stays short.
pub fn button(ui: &mut Ui, session: &mut Session) {
    let enabled = session.is_settled();
    let button = Button::new("").min_size(ui.spacing().interact_size);
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            let (response, _) = MenuButton::from_button(button).ui(ui, |ui| {
                trim::menu(ui, session);
                ui.separator();
                speeds(ui, session);
            });
            paint_sign(ui, &response, Sign::More);
            response
        })
        .inner;
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, MENU));
    response.on_hover_text(MENU);
}

fn speeds(ui: &mut Ui, session: &mut Session) {
    for speed in Speed::ALL {
        let chosen = session.speed() == speed;
        if ui.selectable_label(chosen, speed.name()).clicked() {
            session.set_speed(speed);
        }
    }
    let mut looping = session.is_looping();
    let hint = "At the end of the part used, play it again from its start.";
    // Boxes in a menu have no edge, so an empty one could not be seen.
    let edge = Stroke::new(1.0, palette(ui).weak);
    ui.visuals_mut().widgets.inactive.bg_stroke = edge;
    let field = ui.checkbox(&mut looping, "Loop").on_hover_text(hint);
    if field.changed() {
        session.set_looping(looping);
    }
}

/// What has been typed so far, and what was wrong with it.
#[derive(Clone, Debug, Default)]
struct Typing {
    text: String,
    why: Option<String>,
}

fn width(ui: &Ui, text: String, style: &TextStyle) -> f32 {
    let line = ui
        .painter()
        .layout_no_wrap(text, style.resolve(ui.style()), Color32::PLACEHOLDER);
    line.size().x.ceil()
}

/// Always the same, or the tape would move under the hand that drags an end, as time
/// zero moves with it.
pub fn clock_width(ui: &Ui, session: &Session) -> f32 {
    width(ui, session.longest_clock(), &TextStyle::Monospace)
}

/// The time of the frame on show, and its number if there is room for both. A click
/// turns them into a box to type another in. Laid out from the right.
pub fn readout(ui: &mut Ui, session: &mut Session, screen: &Screen, room: f32) {
    let id = Id::unique("place to go to");
    let clock = clock_width(ui, session);
    let number = width(
        ui,
        format!("frame {}", session.clip.last()),
        &TextStyle::Small,
    );
    let both = clock + ui.spacing().item_spacing.x + number;
    let has_number = both <= room;
    if let Some(typing) = ui.data(|data| data.get_temp::<Typing>(id)) {
        let (width, hint) = if has_number {
            (both, "45 or 1.5 s")
        } else {
            (clock, "1.5 s")
        };
        type_place(ui, session, id, typing, width, hint);
        return;
    }
    let frame = screen.shown().unwrap_or(0);
    let mut show = |text: RichText, width: f32| {
        let label = Label::new(text).selectable(false).extend();
        ui.add_sized(vec2(width, 20.0), label).rect
    };
    let number = has_number.then(|| show(RichText::new(format!("frame {frame}")).small(), number));
    let clock = show(RichText::new(session.clock(frame)).monospace(), clock);
    let area = number.map_or(clock, |number| clock.union(number));
    if is_chosen(ui, session, area, frame) {
        session.pause();
        ui.data_mut(|data| data.insert_temp(id, Typing::default()));
        ui.memory_mut(|memory| memory.request_focus(id));
    }
}

/// Whether the time and number were clicked, or chosen with the keyboard.
fn is_chosen(ui: &Ui, session: &Session, area: Rect, frame: usize) -> bool {
    let settled = session.is_settled();
    let sense = if settled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(area, Id::unique("time and frame"), sense);
    let name = format!("Go to another time or frame than {frame}");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, settled, &name));
    if response.has_focus() {
        let edge = Stroke::new(2.0, palette(ui).accent);
        let around = area.expand(2.0);
        ui.painter()
            .rect_stroke(around, 3.0, edge, StrokeKind::Inside);
    }
    let hint = format!(
        "Frame {frame}. Click to type a frame, from 0 to {}, or a time to go to.",
        session.clip.last()
    );
    response.on_hover_text(hint).clicked()
}

fn type_place(
    ui: &mut Ui,
    session: &mut Session,
    id: Id,
    mut typing: Typing,
    width: f32,
    hint: &str,
) {
    let field = TextEdit::singleline(&mut typing.text)
        .id(id)
        .char_limit(LONGEST)
        .hint_text(hint)
        .desired_width(width);
    let field = ui.add(field).accessible_name("Time or frame to go to");
    if field.changed() {
        typing.why = None;
    }
    if let Some(why) = &typing.why {
        let ink = palette(ui).on_alert;
        field.show_tooltip_text(RichText::new(why).color(ink));
    }
    if field.lost_focus() {
        // Used up here, or they would also mark a point or put a tool down.
        let pressed = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        let (entered, _) = (pressed(Key::Enter), pressed(Key::Escape));
        typing.why = (entered && !typing.text.trim().is_empty())
            .then(|| session.go_to_typed(&typing.text).err())
            .flatten();
        if typing.why.is_none() {
            ui.data_mut(|data| data.remove::<Typing>(id));
            return;
        }
        field.request_focus();
    }
    ui.data_mut(|data| data.insert_temp(id, typing));
}

/// How many frames to move by the wheel over the tape. Shift makes it ten times as
/// many.
pub fn wheel(ui: &Ui, tape: &Response) -> Option<isize> {
    if !tape.hovered() {
        return None;
    }
    let turned: f32 = ui.input(|i| i.events.iter().filter_map(turned).sum());
    // Small movements on a trackpad add up to a frame.
    let kept: f32 = ui.data(|data| data.get_temp(tape.id)).unwrap_or(0.0);
    let all = kept + turned;
    ui.data_mut(|data| data.insert_temp(tape.id, all.fract()));
    let frames = all.trunc() as isize;
    (frames != 0).then_some(frames)
}

/// Down and to the right is on, as in a long page.
fn turned(event: &Event) -> Option<f32> {
    let Event::MouseWheel {
        unit,
        delta,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    // Some systems turn the wheel sideways while Shift is down.
    let along = if delta.x.abs() > delta.y.abs() {
        delta.x
    } else {
        delta.y
    };
    let frames = match unit {
        MouseWheelUnit::Point => along / SWIPE,
        MouseWheelUnit::Line => along,
        MouseWheelUnit::Page => 10.0 * along,
    };
    let frames = if frames.is_finite() { frames } else { 0.0 };
    Some(if modifiers.shift {
        -10.0 * frames
    } else {
        -frames
    })
}
