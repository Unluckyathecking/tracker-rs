//! The line of known length on the video: its ends, its middle, and its length.

use super::overlay::{outlined, plate};
use super::screen::Screen;
use super::theme::palette;
use super::view::View;
use super::widgets::handle;
use crate::model::{Aim, End, Session, Step};
use eframe::egui::{
    CursorIcon, Id, Painter, Pos2, Rect, Response, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
};
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::notation::written;

/// On a line shorter than this on the screen, the middle would be under the ends.
const ROOM_FOR_MIDDLE: f32 = 48.0;

/// A drag that begins this close to the line moves it. Further away it draws a new one.
const REACH: f32 = 8.0;

pub fn show(ui: &Ui, session: &mut Session, screen: &mut Screen, view: View) {
    let active = session.aim() == Aim::Length;
    // The camera may have moved since the line was drawn.
    let frame = screen.shown().unwrap_or(session.frame());
    let line = session.line_in(frame);
    let Some(([a, b], is_own_frame)) = line.filter(|_| active || !session.is_line_hidden()) else {
        return;
    };
    let ends = [view.to_screen(a), view.to_screen(b)];
    let painter = ui.painter().with_clip_rect(view.seen.expand(2.0));
    draw(ui, &painter, ends, active);
    if active && is_own_frame && screen.first_end.is_none() && is_pointed_at(ui, view, ends) {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    // The end being chosen is under the pointer, and a handle would take the click. In
    // the later steps a click on the video means something else.
    let can_change = match session.aim() {
        Aim::Length => screen.first_end.is_none(),
        Aim::Nothing => session.is_settled(),
        _ => false,
    };
    if let Some(length) = known_length(session) {
        let plate = number(&painter, view, ends, &length);
        if can_change && plate.is_some_and(|plate| is_clicked(ui, plate, &length)) {
            session.go_to(Step::Length);
            screen.wants_length = true;
        }
    }
    if can_change && is_own_frame {
        // Whatever comes last is on top, and on a short line that should be the ends.
        if ends[0].distance(ends[1]) >= ROOM_FOR_MIDDLE {
            middle(ui, session, screen, view, active);
        }
        move_ends(ui, session, screen, view, active);
    }
}

fn is_pointed_at(ui: &Ui, view: View, ends: [Pos2; 2]) -> bool {
    let at = ui.ctx().pointer_hover_pos();
    ui.rect_contains_pointer(view.seen) && at.is_some_and(|at| is_close(ends, at))
}

fn is_close([a, b]: [Pos2; 2], at: Pos2) -> bool {
    let along = b - a;
    let part = (at - a).dot(along) / along.length_sq();
    at.distance(a + part.clamp(0.0, 1.0) * along) <= REACH
}

/// Move the whole line with a drag on the video that began on it. Returns whether this
/// is such a drag.
pub fn drag(
    ui: &Ui,
    response: &Response,
    session: &mut Session,
    screen: &mut Screen,
    view: View,
) -> bool {
    let (from, now) = ui.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos()));
    if response.drag_started() {
        let frame = screen.shown().unwrap_or(session.frame());
        let line = session.line_in(frame).filter(|(_, is_own)| *is_own);
        let line = line.filter(|_| screen.first_end.is_none());
        let ends = line.map(|(ends, _)| ends.map(|end| view.to_screen(end)));
        let from = from.filter(|from| ends.is_some_and(|ends| is_close(ends, *from)));
        screen.line_grip = from.map(|from| view.to_video(from));
    }
    let is_dragged = response.dragged() || response.drag_stopped();
    let Some(mut grip) = screen.line_grip.take().filter(|_| is_dragged) else {
        return false;
    };
    if let (Some(now), Some((before, _))) = (now, session.line()) {
        session.move_line(view.to_video(now) - grip);
        // At the edge of the picture, the pointer goes further than the line.
        let after = session.line().map_or(before, |(a, _)| a);
        grip = grip + (after - before);
    }
    screen.line_grip = response.dragged().then_some(grip);
    if response.drag_stopped() {
        session.settle();
        screen.wants_length = session.is_drafting();
    }
    true
}

fn draw(ui: &Ui, painter: &Painter, [a, b]: [Pos2; 2], active: bool) {
    let colour = palette(ui).now;
    outlined(painter, [a, b], if active { 3.0 } else { 1.5 }, colour);
    let across = (b - a).normalized().rot90() * if active { 0.0 } else { 6.0 };
    for end in [a, b] {
        outlined(painter, [end - across, end + across], 1.5, colour);
    }
}

/// The length in use, which a line just drawn does not have.
fn known_length(session: &Session) -> Option<String> {
    let calibration = &session.project().calibration;
    match calibration.scale {
        Some(Scale::Line { length, .. }) if !session.is_drafting() => {
            Some(written(&format!("{length} {}", calibration.unit)))
        }
        _ => None,
    }
}

/// Past the upper end, away from the axes and what moves beside the line. If that end is
/// out of sight there is none.
fn number(painter: &Painter, view: View, [a, b]: [Pos2; 2], length: &str) -> Option<Rect> {
    let (low, high) = if a.y > b.y { (a, b) } else { (b, a) };
    let at = high + (high - low).normalized() * 20.0;
    let is_seen = view.is_in_sight(high);
    is_seen.then(|| plate(painter, view.seen, at, length))
}

fn is_clicked(ui: &Ui, plate: Rect, length: &str) -> bool {
    let button = ui.interact(plate, Id::unique("length on the line"), Sense::click());
    let name = format!("Change the length, {length}");
    button.widget_info(|| WidgetInfo::labeled(Role::Button, true, &name));
    if button.hovered() || button.has_focus() {
        let edge = Stroke::new(2.0, palette(ui).now);
        ui.painter()
            .rect_stroke(plate, 4.0, edge, StrokeKind::Outside);
    }
    button
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Change this length.")
        .clicked()
}

fn middle(ui: &Ui, session: &mut Session, screen: &mut Screen, view: View, active: bool) {
    let Some((a, b)) = session.line() else {
        return;
    };
    let at = view.to_screen(a).lerp(view.to_screen(b), 0.5);
    let handle = handle(ui, at, "Middle of the line", view.scale);
    screen.is_held |= handle.is_held();
    if active || handle.is_lit() {
        handle.paint(ui, at, palette(ui).now);
    }
    if let Some(by) = handle.moved {
        let by = by / view.scale;
        session.move_line(Point::new(f64::from(by.x), f64::from(by.y)));
    }
    if handle.is_let_go() {
        session.settle();
    }
    let hint = if session.is_scale_even() {
        "Drag to move the whole line. This changes no results."
    } else {
        "Drag to move the whole line. This can change the results, because the \
         picture is corrected for the lens or the camera."
    };
    handle.response.on_hover_text(hint);
}

fn move_ends(ui: &Ui, session: &mut Session, screen: &mut Screen, view: View, active: bool) {
    for (end, name) in [
        (End::First, "First end of the line"),
        (End::Second, "Second end of the line"),
    ] {
        let Some((a, b)) = session.line() else {
            return;
        };
        let at = view.to_screen(if end == End::First { a } else { b });
        let handle = handle(ui, at, name, view.scale);
        screen.is_held |= handle.is_held();
        if active || handle.is_lit() {
            handle.paint(ui, at, palette(ui).now);
        }
        if let Some(by) = handle.moved {
            session.move_end(end, view.to_video(at + by));
        }
        if handle.is_let_go() {
            session.settle();
        }
        handle
            .response
            .on_hover_text("Drag this end to where the known length ends.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::session;
    use tracker_core::geom::Point;
    use tracker_core::notation::{Decimal, Notation, Style, within};

    #[test]
    fn the_length_on_the_line_has_the_comma_that_was_chosen() {
        let mut session = session();
        session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
        session.length_text = "2.45".into();
        session.set_length();
        assert_eq!(known_length(&session).as_deref(), Some("2.45 m"));
        let notation = Notation {
            style: Style::with(Decimal::Comma),
            ..Notation::default()
        };
        within(notation, || {
            assert_eq!(known_length(&session).as_deref(), Some("2,45 m"));
        });
    }
}
