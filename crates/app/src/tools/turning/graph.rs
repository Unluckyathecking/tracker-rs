//! A small graph of the angle, or of how fast it changes, against time.

use super::model::Unit;
use super::words::Quantity;
use super::work::Work;
use crate::model::Session;
use crate::ui::Along;
use crate::ui::theme::palette;
use eframe::egui::{Sense, Stroke, Ui, vec2};
use egui_plot::{AxisHints, GridInput, GridMark, Line, Plot, PlotPoints, Points, VLine};
use tracker_core::notation::written;

/// Of all points, or a long clip would be slow to draw.
const MOST_POINTS: usize = 2000;

/// In points, the least room for a number: along the time axis and up the side.
const ROOM: [f32; 2] = [45.0, 30.0];

/// The plot hands out the length on its axis of this many points.
const LEAST_GAP: f32 = 8.0;

/// Returns the frame of the point nearest to a click.
pub fn show(
    ui: &mut Ui,
    session: &Session,
    work: &Work,
    quantity: Quantity,
    unit: Unit,
    height: f32,
) -> Option<usize> {
    let rows = &session.analysis().rows;
    let every = rows.len().div_ceil(MOST_POINTS).max(1);
    let found: Vec<(usize, f64, f64, f64)> = rows
        .iter()
        .zip(&work.rows)
        .step_by(every)
        .filter_map(|(row, at)| {
            let value = quantity.of(at.as_ref().ok()?, unit)?;
            Some((row.frame, row.state.time, value.value, 1.96 * value.sigma))
        })
        .collect();
    if found.len() < 2 {
        return None;
    }
    let here = rows.iter().find(|row| row.frame == session.frame());
    let p = palette(ui);
    let largest = found.iter().map(|at| at.2.abs()).fold(0.0, f64::max);
    let (on_x, on_y) = (Along::time(), Along::new(&quantity.unit(unit), largest));
    let (lines_x, lines_y) = (on_x.clone(), on_y.clone());
    let side = on_y.label(quantity.symbol());
    let time = AxisHints::new_x().label(on_x.label("Time"));
    let plot = Plot::new("turning")
        .height(height)
        .custom_x_axes(vec![time.label_spacing(ROOM[0] - 1.0..=ROOM[0])])
        .y_axis_label(side)
        .grid_spacing(LEAST_GAP..=300.0)
        .x_grid_spacer(move |seen| lines_x.marks(seen, |seen| marks(&seen, ROOM[0])))
        .y_grid_spacer(move |seen| lines_y.marks(seen, |seen| marks(&seen, ROOM[1])))
        .x_axis_formatter(move |mark, _| number(on_x.mark(mark)))
        .y_axis_formatter(move |mark, _| number(on_y.mark(mark)))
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
    let name = format!("Small graph of {} against time", quantity.symbol());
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
    let ten = 10_f64.powf(least.log10().floor());
    let rounds = [1.0, 2.0, 5.0, 10.0].map(|times| times * ten);
    let step_size = rounds.into_iter().find(|step| *step >= least);
    let step_size = step_size.unwrap_or(10.0 * ten);
    let (from, to) = seen.bounds;
    let (first, last) = ((from / step_size).ceil(), (to / step_size).floor());
    if !(step_size.is_normal() && first.is_finite() && last.is_finite()) {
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
    let decimals = (-mark.step_size.log10().floor()).clamp(0.0, 9.0) as usize;
    let text = format!("{:.decimals$}", mark.value);
    if text.trim_matches(['-', '0', '.']).is_empty() {
        return "0".to_owned();
    }
    written(&text).replace('-', "−")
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
