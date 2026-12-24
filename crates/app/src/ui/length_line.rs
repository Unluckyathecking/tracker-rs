//! The line of known length on the video: its ends, its middle, and its length.

use super::overlay::{outlined, plate};
use super::screen::Screen;
use super::theme::palette;
use super::view::View;
use super::widgets::handle;
use crate::model::{Aim, End, Session, Step};
use eframe::egui::{
    CursorIcon, Id, Painter, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
};
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;

/// On a line shorter than this on the screen, the middle would be under the ends.
const ROOM_FOR_MIDDLE: f32 = 48.0;

pub fn show(ui: &Ui, session: &mut Session, screen: &mut Screen, view: View) {
    let active = session.aim() == Aim::Length;
    let Some((a, b)) = session
        .line()
        .filter(|_| active || !session.is_line_hidden())
    else {
        return;
    };
    let ends = [view.to_screen(a), view.to_screen(b)];
    let painter = ui.painter().with_clip_rect(view.rect.expand(2.0));
    draw(ui, &painter, ends, active);
    // The end being chosen is under the pointer, and a handle would take the click. In
    // the later steps a click on the video means something else.
    let can_change = match session.aim() {
        Aim::Length => screen.first_end.is_none(),
        Aim::Nothing => session.is_settled(),
        _ => false,
    };
    if let Some(length) = known_length(session) {
        let plate = number(&painter, view, ends, &length);
        if can_change && is_clicked(ui, plate, &length) {
            session.go_to(Step::Length);
            screen.wants_length = true;
        }
    }
    if can_change {
        // Whatever comes last is on top, and on a short line that should be the ends.
        if ends[0].distance(ends[1]) >= ROOM_FOR_MIDDLE {
            middle(ui, session, screen, view, active);
        }
        move_ends(ui, session, screen, view, active);
    }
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
            Some(format!("{length} {}", calibration.unit))
        }
        _ => None,
    }
}

/// Past the upper end, away from the axes and what moves beside the line.
fn number(painter: &Painter, view: View, [a, b]: [Pos2; 2], length: &str) -> Rect {
    let (low, high) = if a.y > b.y { (a, b) } else { (b, a) };
    let at = high + (high - low).normalized() * 20.0;
    plate(painter, view.rect, at, length)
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
        .on_hover_text("Change this length, or its unit.")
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
    handle
        .response
        .on_hover_text("Drag to move the whole line. This changes no results.");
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
