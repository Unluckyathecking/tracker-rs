//! A small graph of one of the numbers against time.

use super::words;
use super::work::Work;
use crate::model::Session;
use crate::ui::theme::palette;
use crate::ui::{Along, number_on_axis, steps};
use eframe::egui::{Sense, Stroke, Ui, vec2};
use egui_plot::{AxisHints, GridInput, GridMark, Line, Plot, PlotPoints, Points, VLine};
use tracker_core::analysis::Quantity;

/// Of all points, or a long clip would be slow to draw.
const MOST_POINTS: usize = 2000;

/// In points, the least room for a number: along the time axis and up the side.
const ROOM: [f32; 2] = [45.0, 30.0];

/// The plot hands out the length on its axis of this many points.
const LEAST_GAP: f32 = 8.0;

/// The frame, the time, the value and half of its interval, for at most this many points.
pub fn values(
    session: &Session,
    work: &Work,
    quantity: Quantity,
    most: usize,
) -> Vec<(usize, f64, f64, f64)> {
    let rows = session.analysis().rows.iter().zip(&work.rows);
    let found = rows.filter_map(|(row, at)| {
        let value = quantity.of(&at.as_ref()?.state)?;
        Some((row.frame, row.state.time, value.value, 1.96 * value.sigma))
    });
    let found: Vec<_> = found.collect();
    // Only now, or all that are left could be rows without a value.
    let every = found.len().div_ceil(most).max(1);
    found.into_iter().step_by(every).collect()
}

/// Returns the frame of the point nearest to a click.
pub fn show(
    ui: &mut Ui,
    session: &Session,
    work: &Work,
    quantity: Quantity,
    height: f32,
) -> Option<usize> {
    let rows = &session.analysis().rows;
    let found = values(session, work, quantity, MOST_POINTS);
    if found.len() < 2 {
        return None;
    }
    let here = rows.iter().find(|row| row.frame == session.frame());
    let p = palette(ui);
    let most = |most: f64, at: &(usize, f64, f64, f64)| most.max(at.2.abs());
    let up = Along::new(
        &words::unit(session, quantity),
        found.iter().fold(0.0, most),
    );
    let side = up.label(quantity.symbol());
    let across = Along::time();
    let time = AxisHints::new_x().label(across.label("Time"));
    let plot = Plot::new("relative")
        .height(height)
        .custom_x_axes(vec![time.label_spacing(ROOM[0] - 1.0..=ROOM[0])])
        .y_axis_label(side)
        .grid_spacing(LEAST_GAP..=300.0)
        .x_grid_spacer(|seen| across.marks(seen, |seen| marks(&seen, ROOM[0])))
        .y_grid_spacer(|seen| up.marks(seen, |seen| marks(&seen, ROOM[1])))
        .x_axis_formatter(|mark, _| number(across.mark(mark)))
        .y_axis_formatter(|mark, _| number(up.mark(mark)))
        .sense(Sense::click())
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
        if let Some(here) = here {
            plot.vline(VLine::new("", here.state.time).color(p.now).width(2.0));
        }
        for (_, time, value, half) in &found {
            let ends = vec![[*time, value - half], [*time, value + half]];
            let bar = Line::new("", PlotPoints::from(ends));
            plot.line(bar.stroke(Stroke::new(1.0, p.data.gamma_multiply(0.6))));
        }
        let dots: Vec<[f64; 2]> = found.iter().map(|(_, t, value, _)| [*t, *value]).collect();
        plot.points(
            Points::new("", PlotPoints::from(dots))
                .radius(2.0)
                .color(p.data),
        );
    });
    let clicked = shown.response.interact_pointer_pos();
    let clicked = clicked.filter(|_| shown.response.clicked());
    let time = clicked.map(|at| shown.transform.value_from_position(at).x);
    let name = format!("Small graph of relative {} against time", quantity.symbol());
    shown.response.accessible_name(name);
    let nearest = |time: f64| {
        let off = |at: &(usize, f64, f64, f64)| (at.1 - time).abs();
        found.iter().min_by(|a, b| off(a).total_cmp(&off(b)))
    };
    time.and_then(nearest).map(|at| at.0)
}

/// Lines a round step apart, so far from each other that each has a number.
///
/// Steps of 10 alone would leave a graph this small without any.
fn marks(seen: &GridInput, room: f32) -> Vec<GridMark> {
    let least = seen.base_step_size * f64::from(room / LEAST_GAP);
    if !least.is_normal() {
        return Vec::new();
    }
    let [step_size, ..] = steps(least);
    let (from, to) = seen.bounds;
    let (first, last) = ((from / step_size).ceil(), (to / step_size).floor());
    if !(first.is_finite() && last.is_finite()) {
        return Vec::new();
    }
    let count = (last - first).clamp(-1.0, 200.0) + 1.0;
    let value = |at: usize| (first + at as f64) * step_size;
    (0..count as usize)
        .map(|at| GridMark {
            value: value(at),
            step_size,
        })
        .collect()
}

fn number(mark: GridMark) -> String {
    number_on_axis(mark.value, mark.step_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(from: f64, to: f64, height: f64) -> Vec<String> {
        let base_step_size = (to - from) / height * f64::from(LEAST_GAP);
        let bounds = (from, to);
        let seen = GridInput {
            bounds,
            base_step_size,
        };
        marks(&seen, ROOM[1]).into_iter().map(number).collect()
    }

    #[test]
    fn a_small_graph_has_numbers_whatever_its_range() {
        assert_eq!(numbers(-8.0, -1.2, 130.0), ["−8", "−6", "−4", "−2"]);
        assert_eq!(numbers(-0.3, 0.9, 130.0), ["0", "0.5"]);
        assert_eq!(numbers(0.0, 1100.0, 130.0), ["0", "500", "1000"]);
        for size in [0.013, 0.7, 1.9, 4.2, 9.9, 37.0, 640.0] {
            let some = numbers(0.31 * size, 1.31 * size, 130.0);
            assert!((2..=5).contains(&some.len()), "{size}: {some:?}");
        }
    }

    #[test]
    fn a_range_that_makes_no_sense_has_no_numbers() {
        assert!(numbers(f64::NAN, 1.0, 130.0).is_empty());
        assert!(numbers(0.0, f64::INFINITY, 130.0).is_empty());
        assert!(numbers(1.0, 1.0, 130.0).is_empty());
    }
}
