//! Draws the points, how sure they are both ways, and the line.

use super::model::{Point, View};
use crate::model::Session;
use crate::ui::theme::palette;
use crate::ui::{Placed, Scatter, object_colour, points};
use eframe::egui::{EventFilter, Key, Modifiers, Pos2, Response, Role, Ui, WidgetInfo};
use egui_plot::{Line, PlotPoint, PlotTransform};

/// The least height that still shows anything.
pub const LEAST: f32 = 88.0;

/// How near to a point a click has to be.
const NEAR: f32 = 20.0;

pub fn show(ui: &mut Ui, session: &mut Session, view: &View, height: f32) {
    let p = palette(ui);
    let look = session.chosen_object().look;
    let colour = object_colour(ui, look);
    let now = session.frame();
    let placed = view.points.iter().map(|point| Placed {
        at: [point.dot.time, point.dot.value],
        halves: point.halves,
    });
    let graph = Scatter {
        id: "any graph",
        across: &view.across,
        up: &view.up,
        points: &placed.collect::<Vec<_>>(),
        height,
    };
    let shown = graph.show(ui, colour.gamma_multiply(0.45), |plot| {
        if let Some(Ok(line)) = &view.line {
            let line = Line::new("line of best fit", line.ends.to_vec());
            plot.line(line.color(p.fit).width(2.0).allow_hover(false));
        }
        let dots: Vec<_> = view.points.iter().map(|point| point.dot).collect();
        points(plot, &dots, look, colour);
        if let Some(now) = dots.iter().find(|dot| dot.frame == now) {
            let ring = egui_plot::Points::new("now", [now.time, now.value]).radius(6.0);
            plot.points(ring.filled(false).color(p.now).allow_hover(false));
        }
    });
    name(&shown.response, view);
    point(ui, session, view, &shown.response, &shown.transform);
}

fn name(response: &Response, view: &View) {
    let to_check = match view.to_check() {
        0 => String::new(),
        n => format!(", {n} to check"),
    };
    let name = format!(
        "{} against {}, {} points{to_check}",
        view.up.label(),
        view.across.label(),
        view.points.len()
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, &name));
}

/// Go to the point that was clicked, or from frame to frame with the arrow keys.
fn point(
    ui: &Ui,
    session: &mut Session,
    view: &View,
    response: &Response,
    transform: &PlotTransform,
) {
    if !session.is_settled() {
        return;
    }
    if response.clicked()
        && let Some(at) = response.interact_pointer_pos()
        && let Some(frame) = nearest(&view.points, transform, at)
    {
        session.pause();
        session.show(frame);
    }
    if response.has_focus() && ui.memory(|m| m.top_modal_layer().is_none()) {
        let filter = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
        let pressed = |key| ui.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, key));
        let on = pressed(Key::ArrowRight) + pressed(Key::ArrowUp);
        let back = pressed(Key::ArrowLeft) + pressed(Key::ArrowDown);
        if on != back {
            session.step_by(on as isize - back as isize);
        }
    }
}

/// The frame of the point that is meant. Where a path crosses itself it is the one nearest
/// to the click.
fn nearest(all: &[Point], transform: &PlotTransform, at: Pos2) -> Option<usize> {
    let away = |point: &Point| {
        let place = PlotPoint::new(point.dot.time, point.dot.value);
        transform.position_from_point(&place).distance(at)
    };
    let all = all.iter().map(|point| (point.dot.frame, away(point)));
    let (frame, away) = all.min_by(|a, b| a.1.total_cmp(&b.1))?;
    (away <= NEAR).then_some(frame)
}
