//! The video, and everything that can be done by pointing at it.

use super::overlay;
use super::screen::Screen;
use super::view::View;
use super::widgets::{arrows, keep_arrows};
use crate::model::{Aim, Session};
use eframe::egui::{Color32, CursorIcon, Id, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2};
use tracker_core::geom::Point;

pub fn show(ui: &mut Ui, session: &mut Session, screen: &mut Screen) {
    let space = ui.available_rect_before_wrap();
    ui.advance_cursor_after_rect(space);
    let view = View::fit(space, &session.clip);
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    match screen.texture() {
        Some(texture) => ui
            .painter()
            .image(texture.id(), view.rect, whole, Color32::WHITE),
        None => ui.painter().rect_filled(view.rect, 0.0, Color32::BLACK),
    };
    let response = canvas(ui, session, view);
    let target = point(ui, &response, session, screen, view);
    overlay::show(ui, session, screen, view);
    // Tracking finds the middle by itself, and the loupe would hide what to click.
    let exact = session.aim() != Aim::Follow || screen.cross.is_some();
    if let Some(target) = target.filter(|_| exact) {
        overlay::loupe(ui, screen, view, target);
    }
}

fn canvas(ui: &Ui, session: &Session, view: View) -> Response {
    let id = Id::unique("video canvas");
    let response = ui.interact(view.rect, id, Sense::click_and_drag());
    let name = match session.aim() {
        Aim::Nothing => "Video",
        Aim::Length => "Video. Arrow keys move the cross, Enter sets each end of the line",
        Aim::Follow => "Video. Arrow keys move the cross, Enter tracks what is under it",
        Aim::Place => "Video. Arrow keys move the cross, Enter puts a point there",
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, name));
    if session.aim() == Aim::Nothing {
        response
    } else {
        response.on_hover_and_drag_cursor(CursorIcon::Crosshair)
    }
}

/// Act on the pointer or the keyboard. Returns the place aimed at, if any.
fn point(
    ui: &Ui,
    response: &Response,
    session: &mut Session,
    screen: &mut Screen,
    view: View,
) -> Option<Point> {
    let aim = session.aim();
    if aim == Aim::Nothing {
        screen.cross = None;
        screen.first_end = None;
        return None;
    }
    if aim == Aim::Length {
        drag_line(ui, response, session, screen, view);
    } else {
        screen.first_end = None;
    }
    let by_pointer = ui.input(|i| i.pointer.any_released());
    let pointer = response
        .interact_pointer_pos()
        .or(response.hover_pos())
        .map(|p| view.to_video(p));
    move_cross(ui, response, session, screen);
    if ui.input(|i| i.pointer.is_moving()) {
        screen.cross = None;
    }
    let target = screen.cross.or(pointer);
    if response.clicked()
        && let Some(at) = if by_pointer { pointer } else { screen.cross }
    {
        click(session, screen, aim, at);
    } else if let (Some(first), Some(at)) = (screen.first_end, target) {
        session.draw_line(first, at);
    }
    target
}

/// Draw the line from where the button went down to where it is now.
fn drag_line(ui: &Ui, response: &Response, session: &mut Session, screen: &mut Screen, view: View) {
    let ends = ui.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos()));
    if response.dragged()
        && let (Some(from), Some(to)) = ends
    {
        screen.first_end = None;
        session.draw_line(view.to_video(from), view.to_video(to));
    }
    if response.drag_stopped() {
        session.finish_line();
        screen.wants_length = session.is_drafting();
    }
}

fn move_cross(ui: &Ui, response: &Response, session: &Session, screen: &mut Screen) {
    if !response.has_focus() {
        screen.cross = None;
        return;
    }
    keep_arrows(ui, response.id);
    let (w, h) = (session.clip.width as f64, session.clip.height as f64);
    let by_keyboard = !ui.input(|i| i.pointer.any_down() || i.pointer.any_released());
    if by_keyboard {
        let at = screen.cross.unwrap_or(Point::new(w / 2.0, h / 2.0));
        let by = arrows(ui).unwrap_or_default();
        let (x, y) = (at.x + f64::from(by.x), at.y + f64::from(by.y));
        screen.cross = Some(Point::new(x.clamp(0.0, w), y.clamp(0.0, h)));
    }
}

fn click(session: &mut Session, screen: &mut Screen, aim: Aim, at: Point) {
    if aim != Aim::Length {
        if let Some(frame) = screen.shown() {
            session.click(frame, at);
        }
        return;
    }
    // Two clicks draw a line as well as a drag does.
    match screen.first_end.take() {
        None => screen.first_end = Some(at),
        Some(first) => {
            session.draw_line(first, at);
            session.finish_line();
            screen.wants_length = session.is_drafting();
        }
    }
}
