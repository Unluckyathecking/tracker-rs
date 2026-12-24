//! The video, and everything that can be done by pointing at it.

use super::screen::Screen;
use super::sight::{Act, Press, Why};
use super::toolbox::Toolbox;
use super::view::View;
use super::widgets::{arrows, keep_arrows};
use super::{cross, overlay, touch};
use crate::model::{Aim, Session, Tool};
use eframe::egui::{
    Align2, Color32, CursorIcon, FontId, Id, Pos2, Rect, Response, Role, Sense, Ui, WidgetInfo,
    pos2,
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
    if let Some(frame) = screen.shown() {
        screen.sight.send(ui, frame, view, screen.is_blank());
    }
    let in_hand = session.aim() == Aim::InHand;
    let takes_clicks = match session.aim() {
        Aim::Nothing => false,
        Aim::InHand => tools.takes_touches(session),
        _ => true,
    };
    let response = canvas(ui, session, view, takes_clicks);
    let target = if in_hand {
        touch::act(ui, &response, session, screen, view, tools)
    } else {
        screen.drag = None;
        point(ui, &response, session, screen, view)
    };
    overlay::show(ui, session, screen, view);
    tools.paint(ui, view, session, screen, target.filter(|_| in_hand));
    if screen.is_blank() {
        say_blank(ui, view);
    }
    // Tracking finds the middle by itself, and the loupe would hide what to click.
    let exact = session.aim() != Aim::Object(Tool::Follow) || screen.cross.is_some();
    if let Some(target) = target.filter(|_| exact) {
        overlay::loupe(ui, screen, view, target);
    }
}

fn say_blank(ui: &Ui, view: View) {
    let text = "This picture could not be read from the video.";
    let (middle, font) = (Align2::CENTER_CENTER, FontId::proportional(15.0));
    let at = view.rect.center();
    ui.painter().text(at, middle, text, font, Color32::WHITE);
}

fn canvas(ui: &Ui, session: &Session, view: View, takes_clicks: bool) -> Response {
    let id = Id::unique("video canvas");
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
    let ended = screen.sight.listen(ui, session);
    let aim = session.aim();
    if aim == Aim::Nothing {
        let keyed = if screen.cross.is_some() {
            cross::listen(ui, response, session, screen)
        } else {
            Vec::new()
        };
        screen.put_cross(ui.ctx(), None);
        screen.first_end = None;
        // These were made before a button that put the tool down.
        let acts = ended.iter().map(|(press, _)| press.act);
        let acts = acts.chain(keyed.iter().map(|(act, _)| *act));
        for act in acts.filter(|act| act.aim != Aim::Nothing) {
            screen.sight.refuse(ui.ctx(), session, act, Why::Changed);
        }
        return None;
    }
    hold(ui, response, session, screen, view);
    if aim != Aim::Length {
        screen.first_end = None;
    }
    let by_pointer = ui.input(|i| i.pointer.any_released());
    let pointer = response
        .interact_pointer_pos()
        .or(response.hover_pos())
        .map(|p| view.to_video(p));
    let keyed = cross::listen(ui, response, session, screen);
    let target = screen.cross.or(pointer);
    if !keyed.is_empty() || !ended.is_empty() {
        for (act, at) in keyed {
            click(ui, session, screen, act, at);
        }
        for (press, to) in ended {
            let_go(ui, response, session, screen, press, to);
        }
    } else if response.clicked()
        && !by_pointer
        && let Some(at) = screen.cross
    {
        // A screen reader asked for it.
        let act = screen.sight.act_at_cross(session, false);
        click(ui, session, screen, act, at);
    } else if let (Some(first), Some(at)) = (screen.first_end, target) {
        session.draw_line(first, at);
    }
    target
}

/// The button is down. Draw the line from where it went down to where it is now.
fn hold(ui: &Ui, response: &Response, session: &mut Session, screen: &mut Screen, view: View) {
    let sight = &mut screen.sight;
    let Some(press) = sight.press() else {
        return;
    };
    let Some(on) = sight.allows(ui.ctx(), session, press.act) else {
        return;
    };
    session.pause();
    if session.aim() == Aim::Length
        && response.dragged()
        && let Some(to) = ui.input(|i| i.pointer.interact_pos())
    {
        screen.first_end = None;
        sight.moves(ui.ctx(), session);
        session.draw_line(on.view.to_video(press.from), view.to_video(to));
    }
}

/// The button was let go: that was a click, or the end of a line.
fn let_go(
    ui: &Ui,
    response: &Response,
    session: &mut Session,
    screen: &mut Screen,
    press: Press,
    to: Pos2,
) {
    let Some(on) = screen.sight.allows(ui.ctx(), session, press.act) else {
        return;
    };
    let limit = ui.options(|o| o.input_options.max_click_dist);
    let is_click = press.from.distance(to) <= limit;
    // The ends of a line are there to be moved, and that is not for here.
    let taken = session.aim() == Aim::Length
        && session.line().is_some()
        && screen.first_end.is_none()
        && !response.clicked()
        && !response.drag_stopped();
    if taken {
        if !is_click && ui.ctx().drag_stopped_id().is_none() {
            // It came and went too quickly for either to be moved.
            screen
                .sight
                .refuse(ui.ctx(), session, press.act, Why::Early);
        }
    } else if is_click {
        click(ui, session, screen, press.act, on.view.to_video(to));
    } else if session.aim() == Aim::Length {
        screen.first_end = None;
        session.draw_line(on.view.to_video(press.from), on.view.to_video(to));
        session.finish_line();
        screen.wants_length = session.is_drafting();
    } else if !press.has_moved {
        let act = press.act;
        screen.sight.refuse(ui.ctx(), session, act, Why::Dragged);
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

/// Something was pointed out in a picture.
fn click(ui: &Ui, session: &mut Session, screen: &mut Screen, mut act: Act, at: Point) {
    // An earlier click in this pass may have asked for another frame.
    act.on = act
        .on
        .filter(|on| on.frame == session.frame() || session.is_following());
    let Some(on) = screen.sight.allows(ui.ctx(), session, act) else {
        return;
    };
    if session.aim() != Aim::Length {
        if on.is_blank {
            // Nobody could see where the object is. The picture may have come since.
            let why = if screen.is_blank() {
                Why::Blank
            } else {
                Why::Early
            };
            screen.sight.refuse(ui.ctx(), session, act, why);
            return;
        }
        let is_mark = session.aim() == Aim::Object(Tool::Mark);
        session.click(on.frame, at);
        if is_mark && !session.object().marks.contains_key(&on.frame) {
            screen.sight.refuse(ui.ctx(), session, act, Why::Unused);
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
