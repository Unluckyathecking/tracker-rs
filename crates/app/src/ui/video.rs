//! The video, and everything that can be done by pointing at it.

use super::screen::{Press, Screen};
use super::toolbox::Toolbox;
use super::view::View;
use super::widgets::{arrows, breaks_off, keep_arrows};
use super::{overlay, touch};
use crate::model::{Aim, Session, Tool};
use crate::tools::Touch;
use eframe::egui::{
    Align2, Color32, CursorIcon, Event, FontId, PointerButton, Rect, Response, Role, Sense, Ui,
    WidgetInfo, pos2,
};
use tracker_core::geom::Point;

pub fn show(ui: &mut Ui, session: &mut Session, screen: &mut Screen, tools: &mut Toolbox) {
    let space = ui.available_rect_before_wrap();
    ui.advance_cursor_after_rect(space);
    let view = View::fit(space, &session.clip);
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().rect_filled(view.rect, 0.0, Color32::BLACK);
    if let Some((texture, covers)) = screen.picture() {
        let place = view.place(covers);
        ui.painter().image(texture, place, whole, Color32::WHITE);
    }
    let in_hand = session.aim() == Aim::InHand;
    let takes_clicks = match session.aim() {
        Aim::Nothing => false,
        Aim::InHand => tools.takes_touches(session),
        _ => true,
    };
    let response = canvas(ui, session, view, takes_clicks);
    // Outside the window a drag goes on, though the button counts as down on nothing.
    let is_down = response.is_pointer_button_down_on() || response.dragged();
    let was_held = std::mem::replace(&mut screen.is_held, takes_clicks && is_down);
    let is_given_up = is_given_up(ui, session, screen, tools);
    let target = if is_given_up {
        None
    } else if in_hand {
        touch::act(ui, &response, session, screen, view, tools)
    } else {
        screen.drag = None;
        point(ui, &response, session, screen, view)
    };
    overlay::show(ui, session, screen, view);
    tools.paint(ui, view, session, screen, target.filter(|_| in_hand));
    screen.is_held &= !is_given_up;
    if was_held && !screen.is_held {
        // A picture may have come meanwhile.
        ui.ctx().request_repaint();
    }
    if screen.is_blank() {
        say_blank(ui, view);
    }
    // Tracking finds the middle by itself, and the loupe would hide what to click.
    let exact = session.aim() != Aim::Object(Tool::Follow) || screen.cross.is_some();
    if let Some(target) = target.filter(|_| exact) {
        overlay::loupe(ui, screen, view, target);
    }
}

/// Escape, another button or another window gives up what the button on the video has
/// done since it went down. Whether that has happened to the button that is down.
fn is_given_up(ui: &Ui, session: &mut Session, screen: &mut Screen, tools: &mut Toolbox) -> bool {
    // A press this near to a handle still counts as on it.
    let reach = ui.style().interaction.interact_radius;
    let here = ui.clip_rect().expand(reach);
    let pressed = |event: &Event| match event {
        Event::PointerButton {
            pos,
            button,
            pressed: true,
            ..
        } if here.contains(*pos) => Some(*button),
        _ => None,
    };
    let pressed = ui.input(|i| i.events.iter().find_map(pressed));
    let is_up =
        |button| ui.input(|i| !i.pointer.button_down(button) && !i.pointer.button_released(button));
    screen.press = screen.press.filter(|press| !is_up(press.button));
    // The program may not hear of a release. So the same button again is a new press, and
    // so is the first button when another one has been given up.
    let is_new = |button: &PointerButton| {
        let is_first = *button == PointerButton::Primary;
        screen
            .press
            .is_none_or(|p| p.button == *button || (p.is_given_up && is_first))
    };
    if let Some(button) = pressed.filter(is_new) {
        session.begin();
        screen.press = Some(Press {
            button,
            first_end: screen.first_end,
            is_given_up: false,
        });
    } else if let Some(press) = &mut screen.press
        && !press.is_given_up
        && breaks_off(ui)
    {
        press.is_given_up = true;
        screen.first_end = press.first_end;
        screen.drag = None;
        ui.ctx().stop_dragging();
        session.give_up();
        tools.touch(session, Touch::GiveUp);
    }
    screen.press.is_some_and(|press| press.is_given_up)
}

fn say_blank(ui: &Ui, view: View) {
    let text = "This picture could not be read from the video.";
    let (middle, font) = (Align2::CENTER_CENTER, FontId::proportional(15.0));
    let at = view.rect.center();
    ui.painter().text(at, middle, text, font, Color32::WHITE);
}

fn canvas(ui: &Ui, session: &Session, view: View, takes_clicks: bool) -> Response {
    let id = ui.scope_id().with("video canvas");
    let response = ui.interact(view.rect, id, Sense::click_and_drag());
    let name = match session.aim() {
        _ if !takes_clicks => "Video",
        Aim::Nothing => "Video",
        Aim::InHand => "Video. Arrow keys move the cross, Enter uses the tool there",
        Aim::Length => "Video. Arrow keys move the cross, Enter sets each end of the line",
        Aim::Object(Tool::Follow) => {
            "Video. Arrow keys move the cross, Enter tracks what is under it"
        }
        Aim::Object(Tool::Mark) => "Video. Arrow keys move the cross, Enter puts a point there",
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, name));
    if takes_clicks {
        response.on_hover_and_drag_cursor(CursorIcon::Crosshair)
    } else {
        response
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
        // On a slow computer the last movement comes together with the release, which
        // has no press any more.
        if session.is_drafting()
            && let (Some((from, _)), Some(to)) = (session.line(), ends.1)
        {
            session.draw_line(from, view.to_video(to));
        }
        session.finish_line();
        screen.wants_length = session.is_drafting();
    }
}

pub fn move_cross(ui: &Ui, response: &Response, session: &Session, screen: &mut Screen) {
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
        // Nobody can see where the object is in a frame without a picture.
        if let Some(frame) = screen.shown().filter(|_| !screen.is_blank()) {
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
