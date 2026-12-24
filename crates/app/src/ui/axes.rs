//! The axes on the video, with what moves and turns them.

use super::canvas::Canvas;
use super::overlay::{outlined, plate};
use super::theme::palette;
use super::view::View;
use super::widgets::{Handle, handle};
use crate::model::{Aim, Session, Step, axes};
use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Ui, Vec2, WidgetInfo, vec2};
use std::f64::consts::FRAC_PI_2;
use tracker_core::geom::Point;

/// Length of the arrows, in points.
const ARROW: f32 = 58.0;

pub fn show(ui: &Ui, session: &mut Session, view: View) {
    // The tool for the axes draws them itself.
    if session.step() == Step::Graph && session.in_hand() != Some(axes::KEY) {
        // Moving them would get in the way of a click that means something else.
        let can_move = session.is_settled() && session.aim() == Aim::Nothing;
        draw(ui, session, view, can_move);
    }
}

impl Canvas<'_> {
    /// The axes, if they are not hidden, and what moves and turns them.
    pub fn axes(&self, session: &mut Session, can_move: bool) {
        draw(self.ui, session, self.view, can_move);
    }
}

fn draw(ui: &Ui, session: &mut Session, view: View, can_move: bool) {
    if session.axes_look().hidden {
        return;
    }
    let zero_at = session.project().zero().place;
    let origin = view.to_screen(zero_at);
    // Zero can be beside the picture as well as on it.
    let room = ui.max_rect();
    let painter = ui.painter().with_clip_rect(room);
    let is_in_sight = room.contains(origin);
    if is_in_sight {
        arrows(&painter, session, origin);
    } else {
        point_to_zero(&painter, room, origin);
    }
    if can_move {
        // Nobody should take hold of an arrow that is not drawn.
        if is_in_sight {
            turn(ui, session, view, origin);
        }
        zero(ui, session, view, zero_at);
    }
}

fn arrows(painter: &Painter, session: &Session, origin: Pos2) {
    let angle = session.project().calibration.angle;
    for (angle, name) in [(angle, "x"), (angle + FRAC_PI_2, "y")] {
        let way = on_screen(session.seen_along(angle));
        arrow(painter, origin, way * ARROW);
        let at = origin + way * (ARROW + 13.0);
        painter.circle_filled(at, 9.0, Color32::from_black_alpha(170));
        let font = FontId::proportional(14.0);
        painter.text(at, Align2::CENTER_CENTER, name, font, Color32::WHITE);
    }
}

/// The same way, in points.
fn on_screen(way: Point) -> Vec2 {
    vec2(way.x as f32, way.y as f32)
}

fn arrow(painter: &Painter, from: Pos2, reach: Vec2) {
    let tip = from + reach;
    outlined(painter, [from, tip], 1.5, Color32::WHITE);
    for side in [2.6_f32, -2.6] {
        let barb = Vec2::angled(reach.angle() + side) * 9.0;
        outlined(painter, [tip, tip + barb], 1.5, Color32::WHITE);
    }
}

/// Where to look for a zero that is out of sight.
fn point_to_zero(painter: &Painter, room: Rect, origin: Pos2) {
    let tip = room.shrink(6.0).clamp(origin);
    let way = (origin - room.center()).normalized();
    arrow(painter, tip - way * 24.0, way * 24.0);
    // Clear of the arrow, on the side where there is more room.
    let beside = if way.x.abs() > way.y.abs() {
        vec2(0.0, 24.0 * (room.center().y - tip.y).signum())
    } else {
        way * -44.0
    };
    plate(painter, room, tip + beside, "Zero is this way");
}

fn zero(ui: &Ui, session: &mut Session, view: View, zero_at: Point) {
    let at = view.to_screen(zero_at);
    let handle = handle(ui, at, "Zero point", view.scale);
    handle.paint(ui, at, palette(ui).accent);
    if let Some(mut by) = handle.moved {
        if handle.response.dragged() {
            // Further out nobody could take hold of it again.
            by = ui.max_rect().shrink(8.0).clamp(at + by) - at;
        }
        let scale = f64::from(view.scale);
        let by = Point::new(f64::from(by.x) / scale, f64::from(by.y) / scale);
        session.move_zero(zero_at + by);
    }
    if handle.is_let_go() {
        session.settle();
    }
    handle.response.on_hover_text(
        "Zero. Drag it to measure from somewhere else. It can be beside the picture too.",
    );
}

fn turn(ui: &Ui, session: &mut Session, view: View, origin: Pos2) {
    let angle = session.project().calibration.angle;
    let along = on_screen(session.seen_along(angle));
    let at = origin + along * ARROW;
    let name = "Direction of the axes";
    let handle = handle(ui, at, name, 1.0);
    let tenths = (10.0 * angle.to_degrees()).round();
    // Adding zero makes a plain zero of a negative one.
    let degrees = tenths / 10.0 + 0.0;
    let told = || WidgetInfo::slider(ui.is_enabled(), degrees, name);
    handle.response.widget_info(told);
    if handle.is_lit() {
        handle.paint(ui, at, palette(ui).accent);
        let text = format!("{degrees:.1}°").replace('-', "−");
        let beyond = origin + along * (ARROW + 48.0);
        plate(ui.painter(), view.rect, beyond, &text);
    }
    if let Some(angle) = turned_to(&handle, session, view, origin, tenths) {
        session.turn_axes(angle);
    }
    if handle.is_let_go() {
        session.settle();
    }
    handle.response.on_hover_text(
        "Drag to tilt the axes, for a slope or a tilted camera. Drag further out, or use the \
         arrow keys, to tilt them by very little.",
    );
}

/// The angle that the handle has just been moved to.
fn turned_to(
    handle: &Handle,
    session: &Session,
    view: View,
    origin: Pos2,
    tenths: f64,
) -> Option<f64> {
    /// Level and the like are what is meant when the pointer is this near. Further out
    /// that is a smaller angle.
    const NEAR: f64 = 2.3;
    let by = handle.moved?;
    if !handle.response.dragged() {
        // A tenth of a degree for each press of a key.
        let steps = f64::from(by.x - by.y);
        return Some(((tenths + steps) / 10.0).to_radians());
    }
    let to = handle.response.interact_pointer_pos()? - origin;
    let scale = f64::from(view.scale);
    let pixels = Point::new(f64::from(to.x) / scale, f64::from(to.y) / scale);
    // On zero itself there is no direction.
    let is_away = to.length() > NEAR as f32;
    is_away.then(|| session.angle_through(pixels, NEAR / scale))?
}
