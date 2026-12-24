//! Marks on the tape and the graph where the user says that the object bounced.

use super::theme::palette;
use crate::model::{Graph, Session};
use eframe::egui::{Align2, FontId, Rect, Shape, Stroke, Ui, pos2, vec2};
use egui_plot::{PlotPoint, PlotTransform};
use std::ops::Range;

/// A V under each bounce on the tape, the shape of its path. `x` gives the place of a
/// frame.
pub fn on_tape(ui: &Ui, session: &Session, rect: Rect, x: impl Fn(usize) -> f32) {
    let painter = ui.painter_at(rect);
    let stroke = Stroke::new(2.0, palette(ui).ink);
    for (before, after) in session.bounces() {
        let tip = pos2((x(before) + x(after)) / 2.0, rect.bottom() - 3.0);
        for side in [-4.0, 4.0] {
            painter.line_segment([tip, tip + vec2(side, -7.0)], stroke);
        }
    }
}

/// A line across the graph at each bounce, with its name.
pub fn on_graph(ui: &Ui, graph: &Graph, transform: &PlotTransform) {
    let frame = *transform.frame();
    let painter = ui.painter_at(frame);
    let ink = palette(ui).ink;
    for (before, after) in &graph.bounces {
        let middle = PlotPoint::new((before + after) / 2.0, 0.0);
        let x = transform.position_from_point(&middle).x;
        let line = [pos2(x, frame.top()), pos2(x, frame.bottom())];
        painter.extend(Shape::dashed_line(&line, Stroke::new(1.5, ink), 2.0, 3.0));
        let at = pos2(x + 4.0, frame.bottom() - 3.0);
        let font = FontId::proportional(12.0);
        painter.text(at, Align2::LEFT_BOTTOM, "Bounce", font, ink);
    }
}

/// Cut these stretches of points at each bounce, so that nothing is drawn across one.
pub fn apart(parts: Vec<Range<usize>>, times: &[f64], graph: &Graph) -> Vec<Range<usize>> {
    let bounces = graph.bounces.iter();
    let cuts: Vec<usize> = bounces
        .map(|(_, after)| times.partition_point(|t| t < after))
        .collect();
    let cut = |part: Range<usize>| {
        let from = cuts.partition_point(|cut| *cut <= part.start);
        let to = cuts.partition_point(|cut| *cut < part.end);
        let inside = cuts.get(from..to).unwrap_or_default();
        let starts = [part.start].into_iter().chain(inside.iter().copied());
        let ends = inside.iter().copied().chain([part.end]);
        starts.zip(ends).map(|(a, b)| a..b).collect::<Vec<_>>()
    };
    parts.into_iter().flat_map(cut).collect()
}
