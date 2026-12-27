//! The two small graphs: brightness against distance, and against time.

use super::fringes::Seen;
use super::model::{quantity, time};
use crate::model::Session;
use crate::ui::theme::palette;
use eframe::egui::{Color32, CursorIcon, Rangef, Ui, vec2};
use egui_plot::{
    AxisHints, GridInput, GridMark, Line, Plot, PlotPoints, PlotResponse, PlotUi, Points, VLine,
};
use tracker_core::light::{Channel, Reading};

/// Of all points, or a long clip would be slow to draw.
const MOST_POINTS: usize = 5000;

/// Numbers at steps of 1, 2 or 5, two to five of them. Steps of ten alone can leave one
/// number on a graph this narrow.
fn marks(input: GridInput) -> Vec<GridMark> {
    let (from, to) = input.bounds;
    let least = (to - from) / 4.0;
    if !(least.is_finite() && least > 0.0) {
        return Vec::new();
    }
    let ten = 10.0_f64.powf(least.log10().floor());
    let round = [1.0, 2.0, 5.0, 10.0].map(|part| part * ten);
    let step_size = round.into_iter().find(|step| *step >= least);
    let step_size = step_size.unwrap_or(10.0 * ten);
    let first = (from / step_size).ceil();
    let values = (0..=4).map(|k| (first + f64::from(k)) * step_size);
    let values = values.filter(|value| *value <= to);
    values.map(|value| GridMark { value, step_size }).collect()
}

fn show(
    ui: &mut Ui,
    id: &str,
    height: f32,
    (across, up): (&str, &str),
    draw: impl FnOnce(&mut PlotUi<'_>),
) -> PlotResponse<()> {
    Plot::new(id)
        .height(height)
        .custom_x_axes(vec![
            AxisHints::new_x()
                .label(across)
                .label_spacing(Rangef::new(16.0, 32.0)),
        ])
        .x_grid_spacer(marks)
        .y_axis_label(up)
        .allow_zoom(false)
        .allow_drag(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .allow_axis_zoom_drag(false)
        .show_crosshair(false)
        .set_margin_fraction(vec2(0.03, 0.09))
        .label_formatter(|_| None)
        .show(ui, draw)
}

/// Where the camera could show no more, or no less.
fn at_limits(plot: &mut PlotUi<'_>, points: Vec<[f64; 2]>, colour: Color32) {
    plot.points(Points::new("", points).radius(2.5).color(colour));
}

/// Of a line in one picture. The peaks have rings.
pub fn along(ui: &mut Ui, name: &str, seen: &Seen, colour: Channel, height: f32) {
    let points = seen.points(colour);
    let peaks: Vec<[f64; 2]> = seen
        .places()
        .iter()
        .filter_map(|place| {
            let after = points.partition_point(|p| p[0] < place.value);
            let [a, b] = [after.checked_sub(1)?, after].map(|k| points.get(k));
            let ([x, low], [to, high]) = (a?, b?);
            let part = (place.value - x) / (to - x);
            Some([place.value, low + (high - low) * part])
        })
        .collect();
    let limits = seen.at_limits(colour);
    let p = palette(ui);
    let axis = format!("Distance ({})", seen.unit);
    let shown = show(ui, name, height, (&axis, quantity(colour)), |plot| {
        plot.line(
            Line::new("", PlotPoints::from(points))
                .color(p.data)
                .width(1.8),
        );
        at_limits(plot, limits, p.fit);
        plot.points(Points::new("", peaks.clone()).radius(5.0).color(p.ink));
        plot.points(Points::new("", peaks).radius(3.0).color(p.now));
    });
    shown
        .response
        .accessible_name(format!("Small graph of brightness along {name}"));
}

/// Of a region in the frames that have been read. Returns the frame that was clicked.
pub fn over_time(
    ui: &mut Ui,
    session: &Session,
    name: &str,
    readings: &[(usize, Reading)],
    colour: Channel,
    height: f32,
) -> Option<usize> {
    let every = readings.len().div_ceil(MOST_POINTS).max(1);
    let point =
        |(frame, reading): &(usize, Reading)| [time(session, *frame), reading.mean.of(colour)];
    let points: Vec<[f64; 2]> = readings.iter().step_by(every).map(point).collect();
    let is_at_limit = |(_, reading): &&(usize, Reading)| reading.clipped + reading.black > 0;
    let limits = readings.iter().step_by(every).filter(is_at_limit);
    let limits: Vec<[f64; 2]> = limits.map(point).collect();
    let p = palette(ui);
    let now = VLine::new("", time(session, session.frame()));
    let shown = show(ui, name, height, ("Time (s)", quantity(colour)), |plot| {
        plot.vline(now.color(p.now).width(2.0));
        plot.line(
            Line::new("", PlotPoints::from(points))
                .color(p.data)
                .width(1.8),
        );
        at_limits(plot, limits, p.fit);
    });
    let response = shown.response.on_hover_cursor(CursorIcon::PointingHand);
    let clicked = response.clicked().then(|| response.interact_pointer_pos());
    response.accessible_name(format!("Small graph of brightness in {name}"));
    let at = shown.transform.value_from_position(clicked??).x;
    let away = |frame: usize| (time(session, frame) - at).abs();
    let frames = readings.iter().map(|(frame, _)| *frame);
    frames.min_by(|a, b| away(*a).total_cmp(&away(*b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_graph_of_any_width_has_numbers_to_read() {
        for k in 1..400 {
            let to = 1e-4 * 1.05_f64.powi(k);
            let bounds = (-0.03 * to, 1.03 * to);
            let base_step_size = 1.0;
            let marks = marks(GridInput {
                bounds,
                base_step_size,
            });
            assert!((2..=5).contains(&marks.len()), "{} for {to}", marks.len());
            assert!(marks[0].value.abs() < 1e-12 && marks[1].value <= bounds.1);
        }
        let bounds = (1.0, 1.0);
        let base_step_size = 1.0;
        assert!(
            marks(GridInput {
                bounds,
                base_step_size
            })
            .is_empty()
        );
    }
}
