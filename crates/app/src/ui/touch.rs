//! Clicks and drags on the video for the tool in hand.

use super::cross;
use super::screen::Screen;
use super::sight::{Act, Press, Why};
use super::toolbox::Toolbox;
use super::video::with_picture;
use super::view::View;
use crate::model::Session;
use crate::tools::Touch;
use eframe::egui::{Pos2, Response, Ui};
use tracker_core::geom::Point;

/// A button held down for long is a drag even if it never moved this far, in points.
const LEAST: f32 = 4.0;

/// Pass on what is done to the video. Returns the place aimed at, if any.
pub fn act(
    ui: &Ui,
    response: &Response,
    session: &mut Session,
    screen: &mut Screen,
    view: View,
    tools: &mut Toolbox,
) -> Option<Point> {
    screen.first_end = None;
    let ended = screen.sight.listen(ui, session);
    if !tools.takes_touches(session) {
        screen.put_cross(ui.ctx(), None);
        screen.is_dragging = false;
        return None;
    }
    let by_pointer = ui.input(|i| i.pointer.any_released());
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let pointer = pointer.map(|p| view.to_video(p));
    hold(ui, response, session, screen, view, tools);
    let keyed = cross::listen(ui, response, session, screen);
    if keyed.is_empty()
        && ended.is_empty()
        && response.clicked()
        && !by_pointer
        && let Some(at) = screen.cross
    {
        // A screen reader asked for it.
        let act = screen.sight.act_at_cross(session, false);
        click(ui, session, screen, tools, act, at);
    }
    for (act, at) in keyed {
        click(ui, session, screen, tools, act, at);
    }
    for (press, to) in ended {
        let_go(ui, response, session, screen, tools, press, to);
    }
    screen.cross.or(pointer)
}

/// The button is down. It may be dragging something out.
fn hold(
    ui: &Ui,
    response: &Response,
    session: &mut Session,
    screen: &mut Screen,
    view: View,
    tools: &mut Toolbox,
) {
    let Some(press) = screen.sight.press() else {
        return;
    };
    // A handle can be moved where there is no picture.
    let on = if response.is_pointer_button_down_on() {
        with_picture(ui, session, screen, press.act)
    } else {
        screen.sight.allows(ui.ctx(), session, press.act)
    };
    let Some(on) = on else {
        give_up(session, screen, tools);
        return;
    };
    session.pause();
    let to = ui.input(|i| i.pointer.interact_pos());
    let Some(to) = to.filter(|_| response.dragged()) else {
        return;
    };
    screen.is_dragging |= press.from.distance(to) >= LEAST;
    if screen.is_dragging {
        screen.sight.moves(ui.ctx(), session);
        let (from, to) = (on.view.to_video(press.from), view.to_video(to));
        let frame = on.frame;
        tools.touch(session, Touch::Drag { frame, from, to });
    }
}

/// The button was let go: that was a click, or the end of a drag.
fn let_go(
    ui: &Ui,
    response: &Response,
    session: &mut Session,
    screen: &mut Screen,
    tools: &mut Toolbox,
    press: Press,
    to: Pos2,
) {
    let Some(on) = screen.sight.allows(ui.ctx(), session, press.act) else {
        give_up(session, screen, tools);
        return;
    };
    let was_dragging = std::mem::take(&mut screen.is_dragging);
    let limit = ui.options(|o| o.input_options.max_click_dist);
    let is_far = press.from.distance(to) > limit;
    // The window lets a handle have a click this far beside it.
    let near = ui.style().interaction.interact_radius;
    let is_ours = response.clicked() || response.drag_stopped();
    // Handles are there to be moved, and that is not for here.
    let has_moved_handle = press.has_moved && !was_dragging;
    if !is_ours && (has_moved_handle || tools.has_handle_at(press.from, near)) {
        if is_far && ui.ctx().drag_stopped_id().is_none() {
            // It came and went too quickly for the handle to be moved.
            let sight = &mut screen.sight;
            sight.refuse(ui.ctx(), session, press.act, Why::Early);
        }
    } else if was_dragging || is_far {
        if with_picture(ui, session, screen, press.act).is_some() {
            let (from, to) = (on.view.to_video(press.from), on.view.to_video(to));
            let frame = on.frame;
            tools.touch(session, Touch::Drop { frame, from, to });
        }
    } else {
        let at = on.view.to_video(to);
        click(ui, session, screen, tools, press.act, at);
    }
}

/// The picture has changed under a drag, so it is for neither.
fn give_up(session: &mut Session, screen: &mut Screen, tools: &mut Toolbox) {
    if std::mem::take(&mut screen.is_dragging) {
        tools.forget(session);
    }
}

fn click(
    ui: &Ui,
    session: &mut Session,
    screen: &mut Screen,
    tools: &mut Toolbox,
    act: Act,
    at: Point,
) {
    let act = act.unless_another_is_asked_for(session);
    if let Some(on) = with_picture(ui, session, screen, act) {
        let frame = on.frame;
        tools.touch(session, Touch::Click { frame, at });
    }
}
