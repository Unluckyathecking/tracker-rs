//! The video, and everything that can be done by pointing at it.

use super::prompt::named;
use super::screen::Screen;
use super::toolbox::Toolbox;
use super::view::View;
use super::widgets::{arrows, keep_arrows};
use super::{asking, length_line, overlay, touch, zoom};
use crate::model::{Aim, Session, Tool};
use eframe::egui::{
    Align2, Color32, CursorIcon, FontId, Id, Key, Rect, Response, Role, Sense, Ui, WidgetInfo, pos2,
};
use tracker_core::geom::Point;

/// How far from a point a click may be to choose its object, on the screen.
const NEAR: f32 = 14.0;

pub fn show(ui: &mut Ui, session: &mut Session, screen: &mut Screen, tools: &mut Toolbox) {
    let space = ui.available_rect_before_wrap();
    ui.advance_cursor_after_rect(space);
    let space = keep_still(ui, screen, space);
    let view = screen.zoom.view(space, &session.clip);
    let cross = screen.cross;
    zoom::begin(ui);
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    ui.painter().rect_filled(view.seen, 0.0, Color32::BLACK);
    if let Some((texture, covers)) = screen.picture() {
        let place = view.place(covers);
        let painter = ui.painter().with_clip_rect(view.seen);
        painter.image(texture, place, whole, Color32::WHITE);
    }
    let aim = session.aim();
    if screen.aim.replace(aim) != Some(aim) {
        // The middle of a circle is not the end of a line.
        screen.first_end = None;
        screen.line_before = None;
    }
    let in_hand = aim == Aim::InHand;
    let takes_clicks = match aim {
        Aim::Nothing => false,
        Aim::InHand => tools.takes_touches(session),
        _ => true,
    };
    if screen.closes {
        drag_nothing(ui, space);
    }
    zoom::keep_other_buttons(ui, space);
    let response = canvas(ui, session, view, takes_clicks);
    // Outside the window a drag goes on, though the button counts as down on nothing.
    let is_down = response.is_pointer_button_down_on() || response.dragged();
    let was_held = std::mem::replace(&mut screen.is_held, takes_clicks && is_down);
    let target = if in_hand {
        touch::act(ui, &response, session, screen, view, tools)
    } else {
        screen.drag = None;
        if asking::is_about(session) {
            asking::point(ui, &response, session, screen, view)
        } else {
            screen.pointing = asking::Pointing::default();
            point(ui, &response, session, screen, view)
        }
    };
    overlay::show(ui, session, screen, view, takes_clicks);
    tools.paint(ui, view, session, screen, target.filter(|_| in_hand));
    if was_held && !screen.is_held {
        // A picture may have come meanwhile.
        ui.ctx().request_repaint();
    }
    if screen.is_blank() {
        say_blank(ui, view);
    }
    let is_enlarged = asking::paint(ui, session, screen, view, target);
    // Tracking finds the middle by itself, and the loupe would hide what to click.
    let exact = session.aim() != Aim::Object(Tool::Follow) || screen.cross.is_some();
    if let Some(target) = target.filter(|_| exact && !is_enlarged) {
        overlay::loupe(ui, screen, view, target, overlay::Closer::Place);
    }
    zoom::end(ui, screen, space, &session.clip, cross);
}

/// Let a press that is for a menu move nothing here, nor draw anything.
fn drag_nothing(ui: &Ui, space: Rect) {
    let pressed = ui.input(|i| i.pointer.press_origin().filter(|_| i.pointer.any_pressed()));
    let is_here = pressed.is_some_and(|at| {
        // It may be on the menu itself, which can be over the video.
        let layer = ui.ctx().layer_id_at(at);
        space.contains(at) && layer.is_none_or(|layer| layer == ui.layer_id())
    });
    if is_here {
        ui.ctx().stop_dragging();
    }
}

/// The room for the picture. It stays the same from the button going down to its being let
/// go, whatever room the words above come to need. Otherwise the pointer would then be on
/// another place of the video, and both ends of a line would be wrong.
fn keep_still(ui: &Ui, screen: &mut Screen, now: Rect) -> Rect {
    let pressed = ui.input(|i| i.pointer.press_origin());
    let before = screen.room.filter(|before| {
        let is_down = screen.is_held || pressed.is_some_and(|at| before.contains(at));
        // The graph coming beside it is no small change.
        is_down && before.width() == now.width()
    });
    *screen.room.insert(before.unwrap_or(now))
}

fn say_blank(ui: &Ui, view: View) {
    let text = "This picture could not be read from the video.";
    let (middle, font) = (Align2::CENTER_CENTER, FontId::proportional(15.0));
    let at = view.seen.center();
    ui.painter().text(at, middle, text, font, Color32::WHITE);
}

fn canvas(ui: &Ui, session: &Session, view: View, takes_clicks: bool) -> Response {
    let id = Id::unique("video canvas");
    let response = ui.interact(view.seen, id, Sense::click_and_drag());
    let name = match session.aim() {
        _ if !takes_clicks => "Video",
        Aim::Nothing => "Video",
        Aim::InHand => "Video. Arrow keys move the cross, Enter uses the tool there",
        Aim::Length => "Video. Arrow keys move the cross, Enter sets each end of the line",
        Aim::Object(Tool::Follow) if session.is_looking() => "Video. Looking at what you clicked",
        Aim::Object(Tool::Follow) => {
            "Video. Arrow keys move the cross, Enter shows what would be tracked there"
        }
        Aim::Outline if !session.is_chosen() => {
            "Video. Which circle is the object? Choose with the arrow keys, then Enter tracks it. If it is none of them, the button Draw it lets you draw one"
        }
        Aim::Outline if session.has_other_outlines() => {
            "Video. Is this the object? Enter tracks what the circle holds, arrow keys show another. If it is none of them, the button Draw it lets you draw one"
        }
        Aim::Outline => {
            "Video. Is this the object? Enter tracks what the circle holds. If it is another, the button Draw it lets you draw a circle"
        }
        Aim::Circle if session.was_lost_at_once() => {
            "Video. Arrow keys move the cross, Enter puts a point there"
        }
        Aim::Circle => {
            "Video. Arrow keys move the cross, Enter sets the middle of the circle and then its edge"
        }
        Aim::Object(Tool::Mark) => "Video. Arrow keys move the cross, Enter puts a point there",
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, named(session, name)));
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
        if response.clicked()
            && let Some(at) = response.interact_pointer_pos()
        {
            let near = f64::from(NEAR / view.scale);
            session.choose_object_at(view.to_video(at), near);
        }
        return None;
    }
    if aim == Aim::Length {
        if screen.first_end.is_some() && ui.input(|i| i.key_pressed(Key::Escape)) {
            screen.first_end = None;
            bring_back(session, screen);
        }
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
        && !(by_pointer && screen.closes)
        && let Some(at) = if by_pointer { pointer } else { screen.cross }
    {
        let is_typed = !session.length_text.trim().is_empty();
        let is_next = screen.first_end.is_none() && session.takes_length_by_click();
        if by_pointer && is_typed && is_next {
            if session.typed_length().is_err() {
                // As after Enter, back to what cannot be read.
                screen.wants_length = true;
                return target;
            }
            session.set_length();
        }
        // No circle was on show before the length was set, so this only asks about one.
        click(session, screen, session.aim(), at);
    } else if let (Some(first), Some(at)) = (screen.first_end, target) {
        session.draw_line(first, at);
    }
    target
}

/// Draw the line from where the button went down to where it is now.
fn drag_line(ui: &Ui, response: &Response, session: &mut Session, screen: &mut Screen, view: View) {
    if length_line::drag(ui, response, session, screen, view) {
        return;
    }
    let ends = ui.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos()));
    if response.dragged()
        && let (Some(from), Some(to)) = ends
    {
        screen.first_end = None;
        screen.line_before = None;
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
        // What is asked is about the place that was clicked, so Enter means that one.
        let asked = session.asked_at().filter(|_| session.is_asking());
        let seen = screen.zoom.middle().unwrap_or(Point::new(w / 2.0, h / 2.0));
        let start = asked.unwrap_or(seen);
        let at = screen.cross.unwrap_or(start);
        // Unless there are other circles to go through with them.
        let is_free = !session.has_other_outlines();
        let by = is_free.then(|| arrows(ui)).flatten().unwrap_or_default();
        let (x, y) = (at.x + f64::from(by.x), at.y + f64::from(by.y));
        screen.cross = Some(Point::new(x.clamp(0.0, w), y.clamp(0.0, h)));
    }
}

/// No other line was drawn, so what there was before the first click counts again.
fn bring_back(session: &mut Session, screen: &mut Screen) {
    if let Some(before) = screen.line_before.take() {
        session.go_back_to(before);
        screen.wants_length = session.is_drafting();
    }
}

fn click(session: &mut Session, screen: &mut Screen, aim: Aim, at: Point) {
    if aim != Aim::Length {
        // Nobody can see where the object is in a frame without a picture.
        if let Some(frame) = screen.shown().filter(|_| !screen.is_blank()) {
            // One click settles a place to check and goes on to the next.
            let is_early = session.to_check().contains(&frame) && !screen.takes_answers(frame);
            if !is_early {
                session.click(frame, at);
            }
        }
        return;
    }
    // Two clicks draw a line as well as a drag does.
    match screen.first_end.take() {
        None => {
            screen.line_before = Some(session.line_before());
            screen.first_end = Some(at);
        }
        Some(first) => {
            // Two clicks at one place draw none. The first may have been meant for the
            // object, before the length was typed.
            let can_be_object = session.takes_length_by_click();
            session.draw_line(first, at);
            session.finish_line();
            if session.is_drafting() || !can_be_object {
                screen.line_before = None;
                screen.wants_length = session.is_drafting();
            } else {
                bring_back(session, screen);
            }
        }
    }
}
