//! Draws the points, how sure they are both ways, and the line.

use super::model::{Axis, Point, View};
use crate::model::Session;
use crate::ui::theme::palette;
use crate::ui::{is_clear_of_ends, number_on_axis, object_colour, points, steps};
use eframe::egui::{
    EventFilter, Key, Modifiers, Pos2, Rangef, Response, RichText, Role, Ui, WidgetInfo, vec2,
};
use egui_plot::{
    Arrows, AxisHints, Line, Plot, PlotPoint, PlotPoints, PlotTransform, uniform_grid_spacer,
};

/// The least height that still shows anything.
pub const LEAST: f32 = 88.0;

/// How near to a point a click has to be.
const NEAR: f32 = 20.0;

pub fn show(ui: &mut Ui, session: &mut Session, view: &View, height: f32) {
    let p = palette(ui);
    let look = session.chosen_object().look;
    let colour = object_colour(ui, look);
    let now = session.frame();
    let room = vec2(ui.available_width(), height);
    let words = |axis: &Axis, room: f32| {
        // Letters are about this wide.
        let full = axis.label();
        let fits = 7.0 * full.chars().count() as f32 <= room;
        let text = if fits { full } else { axis.short_label() };
        RichText::new(text).size(13.0).color(p.ink)
    };
    let [x_ends, y_ends] = [
        ends(view, |point| (point.dot.time, point.halves[0])),
        ends(view, |point| (point.dot.value, point.halves[1])),
    ];
    let plot = Plot::new("any graph")
        .height(height)
        .min_size(vec2(64.0, 20.0))
        .custom_x_axes(vec![
            AxisHints::new_x()
                .label(words(&view.across, room.x - 60.0))
                .formatter(move |mark, range| {
                    let text = number_on_axis(mark.value, mark.step_size);
                    let half = 1.0 + 3.7 * text.chars().count() as f32;
                    let fits = is_clear_of_ends(mark.value, range, half / room.x);
                    if fits { text } else { String::new() }
                })
                .label_spacing(Rangef::new(32.0, 44.0)),
        ])
        .custom_y_axes(vec![
            AxisHints::new_y()
                .label(words(&view.up, room.y - 50.0))
                .formatter(move |mark, range| {
                    let text = number_on_axis(mark.value, mark.step_size);
                    let fits = is_clear_of_ends(mark.value, range, 10.0 / room.y);
                    if fits { text } else { String::new() }
                })
                .label_spacing(Rangef::new(16.0, 22.0)),
        ])
        .x_grid_spacer(uniform_grid_spacer(|grid| steps(4.5 * grid.base_step_size)))
        .y_grid_spacer(uniform_grid_spacer(|grid| steps(2.5 * grid.base_step_size)))
        .include_x(x_ends[0])
        .include_x(x_ends[1])
        .include_y(y_ends[0])
        .include_y(y_ends[1])
        .grid_color(p.line)
        .grid_fade(0.6)
        .allow_zoom(false)
        .allow_drag(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .allow_axis_zoom_drag(false)
        .show_crosshair(false)
        .set_margin_fraction(vec2(0.04, 0.09))
        .label_formatter(|_| None);
    let shown = plot.show(ui, |plot| {
        let [from, to] = bars(&view.points);
        let bars = Arrows::new("±", from, to).tip_length(0.0);
        plot.arrows(bars.color(colour.gamma_multiply(0.45)).allow_hover(false));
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

/// How far a column reaches, with its ±.
fn ends(view: &View, of: fn(&Point) -> (f64, Option<f64>)) -> [f64; 2] {
    let all = view.points.iter().map(of);
    all.fold(
        [f64::INFINITY, f64::NEG_INFINITY],
        |[low, high], (value, half)| {
            let half = half.unwrap_or(0.0);
            [low.min(value - half), high.max(value + half)]
        },
    )
}

/// From one end of each ± to the other.
fn bars(all: &[Point]) -> [PlotPoints<'static>; 2] {
    // A very long clip would be slow to draw, and its bars lie over each other anyway.
    const MOST: usize = 5000;
    let every = all.len().div_ceil(MOST).max(1);
    let mut from_to = [Vec::new(), Vec::new()];
    for point in all.iter().step_by(every) {
        let (x, y) = (point.dot.time, point.dot.value);
        if let Some(half) = point.halves[0] {
            from_to[0].push([x - half, y]);
            from_to[1].push([x + half, y]);
        }
        if let Some(half) = point.halves[1] {
            from_to[0].push([x, y - half]);
            from_to[1].push([x, y + half]);
        }
    }
    from_to.map(PlotPoints::from)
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
