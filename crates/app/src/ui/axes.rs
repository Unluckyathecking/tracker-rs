//! The axes on the video, with what moves and turns them.

use super::overlay::{outlined, plate};
use super::theme::palette;
use super::view::View;
use super::widgets::handle;
use crate::model::{Aim, Session};
use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Ui, Vec2, WidgetInfo, vec2};

/// Length of the arrows, in points.
const ARROW: f32 = 58.0;

pub fn show(ui: &Ui, session: &mut Session, view: View) {
    let project = session.project();
    let origin = view.to_screen(project.zero().place);
    let angle = project.calibration.angle as f32;
    // Angles go anticlockwise and the screen's y goes down.
    let along = vec2(angle.cos(), -angle.sin());
    let up = vec2(-angle.sin(), -angle.cos());
    let painter = ui.painter().with_clip_rect(view.rect.expand(14.0));
    for (way, name) in [(along, "x"), (up, "y")] {
        arrow(&painter, origin, way * ARROW);
        let at = origin + way * (ARROW + 13.0);
        painter.circle_filled(at, 9.0, Color32::from_black_alpha(170));
        let font = FontId::proportional(14.0);
        painter.text(at, Align2::CENTER_CENTER, name, font, Color32::WHITE);
    }
    // Moving them would get in the way of a click that means something else.
    if session.is_settled() && session.aim() == Aim::Nothing {
        turn(ui, session, view, origin);
        zero(ui, session, view, origin);
    }
}

fn arrow(painter: &Painter, from: Pos2, reach: Vec2) {
    let tip = from + reach;
    outlined(painter, [from, tip], 1.5, Color32::WHITE);
    for side in [2.6_f32, -2.6] {
        let barb = Vec2::angled(reach.angle() + side) * 9.0;
        outlined(painter, [tip, tip + barb], 1.5, Color32::WHITE);
    }
}

fn zero(ui: &Ui, session: &mut Session, view: View, at: Pos2) {
    let name = "Zero point";
    let handle = handle(ui, at, name, view.scale);
    handle.paint(ui, at, palette(ui).accent);
    if let Some(by) = handle.moved {
        session.move_zero(view.to_video(at + by));
    }
    if handle.is_let_go() {
        session.settle();
    }
    handle
        .response
        .on_hover_text("Zero. Drag it to measure from somewhere else.");
}

fn turn(ui: &Ui, session: &mut Session, view: View, origin: Pos2) {
    let angle = session.project().calibration.angle;
    let along = vec2(angle.cos() as f32, -angle.sin() as f32);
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
    if let Some(by) = handle.moved {
        if handle.response.dragged() {
            let pointer = handle.response.interact_pointer_pos();
            let to = snap(pointer.unwrap_or(at) - origin);
            if to.length() > 1.0 {
                session.turn_axes(f64::from(-to.y).atan2(f64::from(to.x)));
            }
        } else {
            // A tenth of a degree for each press of a key.
            let steps = f64::from(by.x - by.y);
            session.turn_axes(((tenths + steps) / 10.0).to_radians());
        }
    }
    if handle.is_let_go() {
        session.settle();
    }
    handle.response.on_hover_text(
        "Drag to tilt the axes, for a slope or a tilted camera. Drag further out, or use the \
         arrow keys, to tilt them by very little.",
    );
}

/// Level and upright are what is meant when the pointer is this near. Further out that
/// is a smaller angle.
fn snap(to: Vec2) -> Vec2 {
    const NEAR: f32 = 2.3;
    vec2(
        if to.x.abs() < NEAR { 0.0 } else { to.x },
        if to.y.abs() < NEAR { 0.0 } else { to.y },
    )
}
