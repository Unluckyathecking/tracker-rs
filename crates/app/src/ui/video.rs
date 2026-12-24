//! The video, and everything that can be done by pointing at it.

use super::screen::Screen;
use super::toolbox::Toolbox;
use super::view::View;
use super::widgets::{arrows, keep_arrows};
use super::{grab, overlay, touch, zoom};
use crate::model::{Aim, Session, Tool};
use eframe::egui::{
    Align2, Color32, CursorIcon, FontId, Id, PointerButton, Rect, Response, Role, Sense, Ui,
    UiBuilder, WidgetInfo, pos2,
};
use tracker_core::geom::Point;

pub fn show(ui: &mut Ui, session: &mut Session, screen: &mut Screen, tools: &mut Toolbox) {
    let space = ui.available_rect_before_wrap();
    ui.advance_cursor_after_rect(space);
    let (room, strip) = zoom::rooms(space, &session.clip);
    let point = follow(session, screen);
    let about = screen.cross.or(point);
    let view = screen.zoom.act(ui, room, &session.clip, about);
    paint(ui, screen, view);
    // What is drawn on it may reach a little past the edge, but not to the buttons.
    let over = &mut ui.new_child(UiBuilder::new().max_rect(room));
    over.shrink_clip_rect(room.expand(6.0));
    work(over, session, screen, view, tools);
    screen.zoom.buttons(ui, strip, view);
}

/// Keep the object in sight as the frames change. Returns where it was last seen.
fn follow(session: &Session, screen: &mut Screen) -> Option<Point> {
    let frame = screen.shown()?;
    let last = session.object().marks.range(..=frame).next_back();
    let point = last.map(|(_, mark)| mark.pixel);
    let is_wanted = !matches!(session.aim(), Aim::Length | Aim::InHand);
    screen.zoom.follow(Some(frame), point.filter(|_| is_wanted));
    point
}

fn paint(ui: &Ui, screen: &Screen, view: View) {
    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    let painter = ui.painter().with_clip_rect(view.room);
    painter.rect_filled(view.rect, 0.0, Color32::BLACK);
    if let Some((texture, covers)) = screen.picture() {
        painter.image(texture, view.place(covers), whole, Color32::WHITE);
    }
}

/// Take what is done to the video, and draw on it.
fn work(ui: &mut Ui, session: &mut Session, screen: &mut Screen, view: View, tools: &mut Toolbox) {
    let in_hand = session.aim() == Aim::InHand;
    let takes_clicks = match session.aim() {
        Aim::Nothing => false,
        Aim::InHand => tools.takes_touches(session),
        _ => true,
    };
    let response = canvas(ui, session, view, takes_clicks);
    let target = if screen.zoom.is_pulled(&response, view) {
        None
    } else if in_hand {
        touch::act(ui, &response, session, screen, view, tools)
    } else {
        screen.drag = None;
        point(ui, &response, session, screen, view)
    };
    let target = target.or(grab_and_draw(ui, &response, session, screen, view));
    tools.paint(ui, view, session, screen, target.filter(|_| in_hand));
    if screen.is_blank() {
        say_blank(ui, view);
    }
    // Tracking finds the middle by itself, and the loupe would hide what to click.
    let exact = session.aim() != Aim::Object(Tool::Follow) || screen.cross.is_some();
    if let Some(target) = target.filter(|_| exact && view.scale < PLAIN) {
        overlay::loupe(ui, screen, view, target);
    }
}

/// Draw what is on the video, and let the points on it be taken hold of. Whatever comes
/// later gets the click, so that is the handle for zero until a point has been chosen.
fn grab_and_draw(
    ui: &Ui,
    video: &Response,
    session: &mut Session,
    screen: &mut Screen,
    view: View,
) -> Option<Point> {
    if session.aim() != Aim::Nothing {
        screen.grab.is_picked = false;
        overlay::show(ui, session, screen, view);
        return None;
    }
    let held = if screen.grab.is_on_top {
        overlay::show(ui, session, screen, view);
        grab::act(ui, video, session, screen, view)
    } else {
        let held = grab::act(ui, video, session, screen, view);
        overlay::show(ui, session, screen, view);
        held
    };
    grab::paint(ui, video, session, screen, view);
    held
}

/// With pixels this large, in points, the loupe would only hide some of them.
const PLAIN: f32 = 6.0;

fn say_blank(ui: &Ui, view: View) {
    let text = "This picture could not be read from the video.";
    let (middle, font) = (Align2::CENTER_CENTER, FontId::proportional(15.0));
    let at = view.seen().center();
    ui.painter().text(at, middle, text, font, Color32::WHITE);
}

fn canvas(ui: &mut Ui, session: &Session, view: View, takes_clicks: bool) -> Response {
    let id = Id::unique("video canvas");
    // Only what is in sight, though its own place is that of the whole picture.
    let mut inside = ui.new_child(UiBuilder::new().max_rect(view.room));
    inside.shrink_clip_rect(view.room);
    let response = inside.interact(view.rect, id, Sense::click_and_drag());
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
    // A click here marks, so the point is dragged by the picture under it.
    if aim == Aim::Object(Tool::Mark)
        && let Some(held) = grab::pull(response, session, screen, view)
    {
        screen.cross = None;
        return Some(held);
    }
    // Drawing a line is the only other drag that means something here.
    if aim != Aim::Length && response.dragged_by(PointerButton::Primary) {
        screen.zoom.pan(response.drag_delta(), view);
    }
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
        .map(|p| view.to_picture(p));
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
        session.draw_line(view.to_picture(from), view.to_picture(to));
    }
    if response.drag_stopped() {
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
        let at = screen.cross;
        let at = at.unwrap_or_else(|| screen.zoom.middle(&session.clip));
        let by = arrows(ui).map(|by| by * screen.zoom.step());
        let (x, y) = by.map_or((0.0, 0.0), |by| (f64::from(by.x), f64::from(by.y)));
        let to = Point::new((at.x + x).clamp(0.0, w), (at.y + y).clamp(0.0, h));
        screen.cross = Some(to);
        if by.is_some() {
            screen.zoom.show(to);
        }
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
