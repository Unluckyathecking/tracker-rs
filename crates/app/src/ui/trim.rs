//! The two ends of the part used, on the tape, and the menu that sets them and time
//! zero at the frame on show.

use super::signs::Sign;
use super::theme::palette;
use super::timeline::Strip;
use super::widgets::{arrows, keep_arrows, paint_sign};
use crate::model::{End, Session};
use eframe::egui::{
    Align2, Button, CursorIcon, FontId, Id, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, containers::menu::MenuButton, pos2, vec2,
};

/// Room to leave at each side of the tape, as the handles stand outside their frames.
/// Otherwise they would cover the place of the first frame.
pub const ROOM: f32 = 12.0;

/// From a frame's place to the middle of the handle beside it, and how wide it is to
/// the pointer and to the eye.
const AWAY: f32 = 10.0;
const REACH: f32 = 16.0;
const WIDE: f32 = 10.0;

const NAME: &str = "Start, end and time zero";

/// Grey out what is not used, and show the frame that is time zero.
pub fn paint(ui: &Ui, session: &Session, rect: Rect, strip: Strip) {
    let p = palette(ui);
    let painter = ui.painter();
    let (start, end) = session.used_part();
    let cover = p.panel.gamma_multiply(0.75);
    if start > 0 {
        let out = rect.with_max_x(strip.x(start) - AWAY);
        painter.rect_filled(out, 3.0, cover);
    }
    if end < session.clip.last() {
        let out = rect.with_min_x(strip.x(end) + AWAY);
        painter.rect_filled(out, 3.0, cover);
    }
    if let Some(zero) = session.time_zero_frame() {
        let at = pos2(strip.x(zero), rect.bottom());
        painter.vline(at.x, rect.y_range(), Stroke::new(1.0, p.ink));
        let font = FontId::proportional(10.0);
        painter.text(at + vec2(2.0, 0.0), Align2::LEFT_BOTTOM, "0", font, p.ink);
    }
}

/// Handles to drag, or to move with the arrow keys once they have the keyboard.
pub fn handles(ui: &Ui, session: &mut Session, rect: Rect, strip: Strip) {
    for (which, side, name, hint) in [
        (
            End::First,
            -1.0,
            "Start of the part used",
            "Drag to leave out what comes before. Nothing is deleted.",
        ),
        (
            End::Second,
            1.0,
            "End of the part used",
            "Drag to leave out what comes after. Nothing is deleted.",
        ),
    ] {
        let place = |session: &Session| {
            let (start, end) = session.used_part();
            if which == End::First { start } else { end }
        };
        let (frame, enabled) = (place(session), session.is_settled());
        let area = |x: f32, width: f32| {
            let middle = pos2(x + side * AWAY, rect.center().y);
            Rect::from_center_size(middle, vec2(width, rect.height()))
        };
        let sense = if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let response = ui.interact(area(strip.x(frame), REACH), Id::unique(name), sense);
        response.widget_info(|| WidgetInfo::slider(enabled, frame as f64, name));
        if enabled {
            follow_hand(ui, session, which, &response, strip.x(frame), strip);
        }
        paint_handle(ui, area(strip.x(place(session)), WIDE), &response, enabled);
        response
            .on_hover_and_drag_cursor(CursorIcon::ResizeHorizontal)
            .on_hover_text(hint);
    }
}

fn follow_hand(
    ui: &Ui,
    session: &mut Session,
    which: End,
    response: &Response,
    x: f32,
    strip: Strip,
) {
    // The handle keeps its distance from the pointer, wherever it was taken hold of.
    if response.drag_started()
        && let Some(from) = ui.input(|i| i.pointer.press_origin())
    {
        ui.data_mut(|data| data.insert_temp(response.id, x - from.x));
    }
    if response.dragged() || response.drag_stopped() {
        if let Some(pointer) = response.interact_pointer_pos() {
            let away: f32 = ui.data(|data| data.get_temp(response.id)).unwrap_or(0.0);
            session.move_part(which, strip.frame(pointer.x + away));
        }
    } else if response.has_focus() {
        keep_arrows(ui, response.id);
        if let Some(by) = arrows(ui) {
            session.step_part(which, (by.x - by.y) as isize);
        }
    }
    if response.drag_stopped() || response.lost_focus() {
        session.settle();
    }
}

fn paint_handle(ui: &Ui, bar: Rect, response: &Response, enabled: bool) {
    let p = palette(ui);
    let painter = ui.painter();
    let lit = response.hovered() || response.dragged() || response.has_focus();
    let fill = if enabled { p.accent } else { p.weak };
    let edge = if lit { p.now } else { p.panel };
    painter.rect(bar, 3.0, fill, Stroke::new(2.0, edge), StrokeKind::Outside);
    let groove = Stroke::new(1.5, p.on_accent);
    painter.vline(bar.center().x, bar.y_range().shrink(7.0), groove);
}

/// What the menu holds is also there with the right button on the tape.
pub fn button(ui: &mut Ui, session: &mut Session) {
    let enabled = session.is_settled();
    let button = Button::new("").min_size(ui.spacing().interact_size);
    let response = ui
        .add_enabled_ui(enabled, |ui| {
            let (response, _) = MenuButton::from_button(button).ui(ui, |ui| menu(ui, session));
            paint_sign(ui, &response, Sign::Ends);
            response
        })
        .inner;
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, NAME));
    response.on_hover_text(NAME);
}

pub fn menu(ui: &mut Ui, session: &mut Session) {
    ui.set_min_width(180.0);
    let mut chose = |name: &str, hint: &str| ui.button(name).on_hover_text(hint).clicked();
    if chose(
        "Start here",
        "Leave out what comes before this frame. Nothing is deleted.",
    ) {
        session.start_here();
    }
    if chose(
        "End here",
        "Leave out what comes after this frame. Nothing is deleted.",
    ) {
        session.end_here();
    }
    if chose("Time zero here", "Count all times from this frame.") {
        session.time_zero_here();
    }
    if session.is_trimmed() && chose("Use the whole clip", "Bring back what was left out.") {
        session.use_whole_clip();
    }
    let first = if session.has_several() {
        "The first point of the first object that has any in the part you use."
    } else {
        "As it was to begin with."
    };
    if session.has_own_time_zero() && chose("Time zero at the first point", first) {
        session.time_zero_at_first_point();
    }
}
