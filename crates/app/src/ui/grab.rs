//! Points on the video: going to one, moving it, and reading what was measured there.

use super::overlay::plate;
use super::screen::Screen;
use super::theme::palette;
use super::view::View;
use super::widgets::{arrows, keep_arrows};
use crate::model::{Aim, Session};
use eframe::egui::{
    Color32, Context, CursorIcon, Id, PointerButton, Pos2, Rect, Response, Role, Sense, Stroke, Ui,
    Vec2, WidgetInfo, vec2,
};
use tracker_core::geom::Point;

/// How near a click has to be to a point, on the screen.
const REACH: f32 = 11.0;

/// The point of the frame on show, while it can be moved.
#[derive(Debug, Default)]
pub struct Grab {
    held: Option<Held>,
    /// A click has chosen it, so it gets the keyboard as soon as it is drawn.
    chosen: bool,
    /// It was chosen that way, so it gets clicks before the handles for the axes do. The
    /// Tab key would go round those if it did so always.
    pub is_on_top: bool,
    /// Whether the arrow keys move it.
    pub is_picked: bool,
}

#[derive(Clone, Copy, Debug)]
struct Held {
    frame: usize,
    /// Where the pointer took hold of it.
    press: Pos2,
    /// Where the point was then.
    from: Point,
}

fn id() -> Id {
    Id::unique("point in this frame")
}

pub fn is_picked(ctx: &Context) -> bool {
    ctx.memory(|m| m.has_focus(id()))
}

/// Take what is done to the points while no tool is in use. Returns the place of the
/// point that is being dragged.
pub fn act(
    ui: &Ui,
    video: &Response,
    session: &mut Session,
    screen: &mut Screen,
    view: View,
) -> Option<Point> {
    screen.grab.is_picked = false;
    if !session.is_settled() {
        screen.grab.held = None;
        return None;
    }
    let handle = handle(ui, session, view);
    if let Some(handle) = &handle {
        if std::mem::take(&mut screen.grab.chosen) {
            handle.request_focus();
            screen.grab.is_on_top = true;
        }
        nudge(ui, handle, session, screen, view);
        screen.grab.is_picked = handle.has_focus();
    }
    screen.grab.is_on_top &= screen.grab.is_picked;
    let held = handle.as_ref();
    let held = held.and_then(|handle| pull(handle, session, screen, view));
    go_to(ui, [Some(video), handle.as_ref()], session, screen, view);
    held
}

/// Draw this over everything else on the video.
pub fn paint(ui: &Ui, video: &Response, session: &Session, screen: &Screen, view: View) {
    if screen.grab.is_picked {
        ring(ui, session, view);
    }
    let handle = ui.ctx().read_response(id());
    let is_over = video.hovered() || handle.is_some_and(|handle| handle.hovered());
    about(ui, is_over, session, screen, view);
}

fn point(session: &Session) -> Option<Point> {
    let mark = session.object().marks.get(&session.frame());
    mark.map(|mark| mark.pixel)
}

fn handle(ui: &Ui, session: &Session, view: View) -> Option<Response> {
    let at = view.to_screen(point(session)?);
    let area = Rect::from_center_size(at, Vec2::splat(2.0 * REACH));
    let handle = ui.interact(area, id(), Sense::click_and_drag());
    let about = session.about_point(session.frame()).replace('\n', ", ");
    let name = format!("Point in this frame. {about}");
    handle.widget_info(|| WidgetInfo::labeled(Role::Slider, true, &name));
    Some(handle.on_hover_and_drag_cursor(CursorIcon::Grab))
}

fn nudge(ui: &Ui, handle: &Response, session: &mut Session, screen: &mut Screen, view: View) {
    if handle.lost_focus() {
        session.settle();
    }
    if !handle.has_focus() {
        return;
    }
    keep_arrows(ui, handle.id);
    if let (Some(by), Some(at)) = (arrows(ui), point(session))
        && screen.has_picture(session.frame())
    {
        let by = by * view.step;
        session.move_point(at + Point::new(by.x.into(), by.y.into()));
        screen.zoom.show(point(session).unwrap_or(at));
    }
}

/// Drag the point of the frame on show, by its handle or on the video itself. Returns
/// where it is meanwhile.
pub fn pull(
    by: &Response,
    session: &mut Session,
    screen: &mut Screen,
    view: View,
) -> Option<Point> {
    let (press, now) = by
        .ctx
        .input(|i| (i.pointer.press_origin(), i.pointer.latest_pos()));
    let frame = session.frame();
    let has_picture = screen.has_picture(frame);
    if by.drag_started_by(PointerButton::Primary) && has_picture {
        let held = press.zip(point(session));
        let held = held.filter(|(press, from)| near(view, *from, *press));
        screen.grab.held = held.map(|(press, from)| Held { frame, press, from });
    }
    // Another frame may have been gone to meanwhile.
    screen.grab.held = screen.grab.held.filter(|held| held.frame == frame);
    let Held { press, from, .. } = screen.grab.held?;
    if let Some(now) = now.filter(|now| *now != press && has_picture) {
        let by = (now - press) / view.scale;
        session.move_point(from + Point::new(by.x.into(), by.y.into()));
    }
    if by.dragged_by(PointerButton::Primary) {
        return point(session);
    }
    screen.grab.held = None;
    screen.grab.chosen = session.aim() == Aim::Nothing;
    session.settle();
    None
}

fn near(view: View, point: Point, at: Pos2) -> bool {
    view.to_screen(point).distance(at) <= REACH
}

/// The frame whose point is nearest to this place on the screen, if one is near.
fn nearest(session: &Session, view: View, at: Pos2) -> Option<usize> {
    let marks = session.object().marks.iter();
    let far = |p: Point| view.to_screen(p).distance(at);
    let all = marks.map(|(frame, mark)| (*frame, far(mark.pixel)));
    let near = all.filter(|(_, far)| *far <= REACH);
    near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(f, _)| f)
}

/// A click on a point goes to its frame, and lets the arrow keys move it. One beside
/// them all lets go of it.
fn go_to(
    ui: &Ui,
    on: [Option<&Response>; 2],
    session: &mut Session,
    screen: &mut Screen,
    view: View,
) {
    // The first point is under the handle for zero until that has been moved away.
    let zero = ui.ctx().read_response(Id::unique("Zero point"));
    let mut all = on.into_iter().flatten().chain(&zero);
    // Enter and Space count as clicks too.
    if !all.any(Response::clicked) || !ui.input(|i| i.pointer.any_released()) {
        return;
    }
    let at = ui.input(|i| i.pointer.latest_pos());
    if let Some(frame) = at.and_then(|at| nearest(session, view, at)) {
        session.pause();
        session.show(frame);
        screen.grab.chosen = true;
        ui.ctx().request_repaint();
    } else {
        ui.memory_mut(|m| m.surrender_focus(id()));
    }
}

/// What was measured at the point that the pointer rests on, or else at the one that
/// the keys move.
fn about(ui: &Ui, is_over: bool, session: &Session, screen: &Screen, view: View) {
    let (pointer, is_down) = ui.input(|i| (i.pointer.hover_pos(), i.pointer.any_down()));
    let pointer = pointer.filter(|_| is_over && !is_down);
    let frame = pointer.and_then(|at| nearest(session, view, at));
    let own = screen.grab.is_picked.then_some(session.frame());
    let Some(frame) = frame.or(own.filter(|_| !is_down)) else {
        return;
    };
    let Some(mark) = session.object().marks.get(&frame) else {
        return;
    };
    let at = view.to_screen(mark.pixel);
    let seen = view.seen();
    if seen.contains(at) {
        // Above it, or below if there is no room.
        let above = at.y - seen.top() > 100.0;
        let away = vec2(0.0, if above { -62.0 } else { 62.0 });
        plate(
            &ui.painter().with_clip_rect(seen),
            seen,
            at + away,
            &session.about_point(frame),
        );
    }
}

/// Another ring around the point that the keys move.
fn ring(ui: &Ui, session: &Session, view: View) {
    let Some(mark) = session.object().marks.get(&session.frame()) else {
        return;
    };
    let at = view.to_screen(mark.pixel);
    let own = (mark.radius as f32 * view.scale).max(6.0);
    // Close up, the object's own ring is out of sight.
    let radius = (own + 5.0).min(28.0);
    let painter = ui.painter().with_clip_rect(view.seen());
    painter.circle_stroke(at, radius, Stroke::new(4.0, Color32::from_black_alpha(170)));
    painter.circle_stroke(at, radius, Stroke::new(2.0, palette(ui).accent));
}
