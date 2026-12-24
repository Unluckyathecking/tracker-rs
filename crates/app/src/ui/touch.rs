//! Clicks and drags on the video for the tool in hand.

use super::screen::Screen;
use super::toolbox::Toolbox;
use super::video::move_cross;
use super::view::View;
use crate::model::Session;
use crate::tools::Touch;
use eframe::egui::{Response, Ui};
use tracker_core::geom::Point;

/// A button held down for long is a drag even if it never moved this far, in points.
const LEAST: f64 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct Drag {
    /// The frame on show when it began.
    frame: usize,
    from: Point,
    to: Point,
    is_far: bool,
}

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
    if !tools.takes_touches(session) {
        screen.cross = None;
        screen.drag = None;
        return None;
    }
    let by_pointer = ui.input(|i| i.pointer.any_released());
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let pointer = pointer.map(|p| view.to_picture(p));
    move_cross(ui, response, session, screen);
    if ui.input(|i| i.pointer.is_moving()) {
        screen.cross = None;
    }
    if let Some(touch) = drag(ui, response, screen, view) {
        tools.touch(session, touch);
    }
    let at = if by_pointer { pointer } else { screen.cross };
    if response.clicked()
        && let (Some(frame), Some(at)) = (seen(screen), at)
    {
        tools.touch(session, Touch::Click { frame, at });
    }
    screen.cross.or(pointer)
}

/// The frame that can be seen, if any.
fn seen(screen: &Screen) -> Option<usize> {
    screen.shown().filter(|_| !screen.is_blank())
}

fn drag(ui: &Ui, response: &Response, screen: &mut Screen, view: View) -> Option<Touch> {
    let (origin, now) = ui.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos()));
    let shown = seen(screen);
    let mut drag = screen.drag.take();
    if response.drag_started() {
        drag = origin.zip(shown).map(|(from, frame)| {
            let from = view.to_picture(from);
            Drag {
                frame,
                from,
                to: from,
                is_far: false,
            }
        });
    }
    let has_ended = response.drag_stopped();
    let mut drag = drag.filter(|_| has_ended || response.dragged())?;
    // Once another picture has come, the pointer means something in that one.
    if let Some(now) = now
        && shown == Some(drag.frame)
    {
        drag.to = view.to_picture(now);
        drag.is_far |= drag.from.distance(drag.to) * f64::from(view.scale) >= LEAST;
    }
    let Drag {
        frame,
        from,
        to,
        is_far,
    } = drag;
    if !has_ended {
        screen.drag = Some(drag);
        return is_far.then_some(Touch::Drag { frame, from, to });
    }
    Some(if is_far {
        Touch::Drop { frame, from, to }
    } else {
        Touch::Click { frame, at: from }
    })
}
