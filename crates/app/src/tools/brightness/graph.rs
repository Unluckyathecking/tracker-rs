//! The two small graphs: brightness against distance, and against time.

use super::fringes::Seen;
use super::model::time;
use crate::model::Session;
use crate::ui::theme::palette;
use crate::ui::{Along, at_limits, small_graph};
use eframe::egui::{CursorIcon, Ui};
use egui_plot::{Line, PlotPoints, Points, VLine};
use std::cmp::Ordering;
use tracker_core::light::{Channel, Reading};

/// Of all points, or a long clip would be slow to draw.
const MOST_POINTS: usize = 5000;

/// Of a line in one picture. The peaks have rings.
pub fn along(ui: &mut Ui, name: &str, seen: &Seen, colour: Channel, height: f32) {
    let points = seen.points(colour);
    let peaks = seen.tops(colour);
    let limits = seen.at_limits(colour);
    let p = palette(ui);
    let across = ("Distance", Along::new(&seen.unit, 0.0));
    let shown = small_graph(ui, name, height, (across, colour.quantity()), |plot| {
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

/// Fewer points that look the same. The lowest and the highest of each group stay, so a
/// flash of a single frame still shows.
fn thinned(points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    if points.len() <= MOST_POINTS {
        return points;
    }
    let group = (2 * points.len()).div_ceil(MOST_POINTS);
    let ends = |group: &[[f64; 2]]| {
        let by_height = |a: &&[f64; 2], b: &&[f64; 2]| a[1].total_cmp(&b[1]);
        let low = group.iter().min_by(by_height).copied();
        let high = group.iter().max_by(by_height).copied();
        let mut ends = [low, high];
        ends.sort_by(|a, b| {
            a.map(|p| p[0])
                .partial_cmp(&b.map(|p| p[0]))
                .unwrap_or(Ordering::Equal)
        });
        ends
    };
    points.chunks(group).flat_map(ends).flatten().collect()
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
    let point =
        |(frame, reading): &(usize, Reading)| [time(session, *frame), reading.mean.of(colour)];
    let points: Vec<[f64; 2]> = thinned(readings.iter().map(point).collect());
    let is_at_limit = |(_, reading): &&(usize, Reading)| reading.clipped + reading.black > 0;
    let limits = thinned(readings.iter().filter(is_at_limit).map(point).collect());
    let p = palette(ui);
    let now = VLine::new("", time(session, session.frame()));
    let across = ("Time", Along::time());
    let shown = small_graph(ui, name, height, (across, colour.quantity()), |plot| {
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
    fn a_flash_of_one_frame_is_on_the_graph_of_a_long_clip() {
        for all in [4999, 5001, 36_000, 123_457] {
            for flash in [0, 1, 17_003 % all, all - 1] {
                let height = |k: usize| if k == flash { 200.0 } else { 10.0 };
                let points: Vec<_> = (0..all).map(|k| [k as f64, height(k)]).collect();
                let fewer = thinned(points);
                assert!(fewer.len() <= MOST_POINTS + 1, "{} of {all}", fewer.len());
                assert!(fewer.contains(&[flash as f64, 200.0]), "{flash} of {all}");
                assert!(fewer.is_sorted_by(|a, b| a[0] <= b[0]));
            }
        }
    }
}
