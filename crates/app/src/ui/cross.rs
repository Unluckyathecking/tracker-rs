//! The cross that the keyboard moves over the video.

use super::keys;
use super::screen::Screen;
use super::sight::Act;
use super::view::View;
use super::widgets::{keep_arrows, step};
use crate::model::Session;
use eframe::egui::{Event, Key, Response, Ui, Vec2};
use tracker_core::geom::Point;

/// Follow the keys through this pass. Returns each click made with them, and where the
/// cross was by then. A slow computer hears of several keys at once.
pub fn listen(
    ui: &Ui,
    response: &Response,
    session: &Session,
    screen: &mut Screen,
    view: View,
) -> Vec<(Act, Point)> {
    let has_focus = response.has_focus();
    if !has_focus && screen.cross.is_none() {
        return Vec::new();
    }
    if has_focus {
        keep_arrows(ui, response.id);
    }
    let (w, h) = (session.clip.width as f64, session.clip.height as f64);
    let middle = if view.is_enlarged() {
        view.to_video(view.shown.center())
    } else {
        Point::new(w / 2.0, h / 2.0)
    };
    let (is_moving, is_held) = ui.input(|i| {
        let mouse = &i.pointer;
        let is_moving = mouse.is_moving() || mouse.delta() != Vec2::ZERO;
        (is_moving, mouse.any_down() || mouse.any_released())
    });
    if has_focus && !is_moving && !is_held {
        screen.put_cross(ui.ctx(), screen.cross.or(Some(middle)));
    }
    let mut clicks = Vec::new();
    let mut is_after = false;
    for event in take(ui, has_focus) {
        let at = screen.cross.unwrap_or(middle);
        if let Some(by) = step(&event) {
            let (x, y) = (at.x + f64::from(by.x), at.y + f64::from(by.y));
            let to = view.nearest(Point::new(x.clamp(0.0, w), y.clamp(0.0, h)));
            if is_held_down(&event) {
                // Nobody counts the steps then, so it has to be seen where it stops.
                screen.put_cross(ui.ctx(), None);
            }
            screen.put_cross(ui.ctx(), Some(to));
        } else if is_click(&event) {
            clicks.push((screen.sight.act_at_cross(session, is_after), at));
        } else if keys::changes(&event) {
            is_after = true;
        } else if is_moving && matches!(event, Event::PointerMoved(_)) {
            // From now on the mouse says where.
            screen.put_cross(ui.ctx(), None);
        }
    }
    if !has_focus {
        screen.put_cross(ui.ctx(), None);
    }
    clicks
}

/// What was done while the video had the keyboard. Its keys are for nothing else then.
fn take(ui: &Ui, has_focus: bool) -> Vec<Event> {
    ui.input_mut(|i| {
        let count = if has_focus {
            i.events.len()
        } else {
            // It had the keyboard until one of these took it away.
            i.events.iter().position(takes_focus).unwrap_or(0)
        };
        let rest = i.events.split_off(count);
        let events = i.events.clone();
        i.events.retain(|event| !is_for(event));
        i.events.extend(rest);
        events
    })
}

/// Whether the cross takes this key while the video has the keyboard.
pub fn is_for(event: &Event) -> bool {
    step(event).is_some() || is_click(event)
}

fn is_held_down(event: &Event) -> bool {
    matches!(event, Event::Key { repeat: true, .. })
}

fn takes_focus(event: &Event) -> bool {
    matches!(
        event,
        Event::PointerButton { pressed: true, .. }
            | Event::Key {
                key: Key::Tab | Key::Escape,
                pressed: true,
                ..
            }
    )
}

fn is_click(event: &Event) -> bool {
    matches!(
        event,
        Event::Key {
            key: Key::Enter | Key::Space,
            pressed: true,
            ..
        }
    )
}
