//! Marks on the tape and the graph where points are missing, and hollow points where
//! the user has asked for estimates.

use super::theme::palette;
use crate::model::{Dot, Graph, Kind, Session};
use eframe::egui::{Button, Color32, Painter, Rect, RichText, Stroke, Ui, pos2};
use egui_plot::{Line, PlotPoint, PlotTransform, PlotUi};

/// The key of the tool that lists the gaps.
pub const KEY: &str = "gaps";

/// From one stripe to the next, in points.
const APART: f32 = 5.0;

/// Stripes over each gap on the tape. `x` gives the place of a frame.
pub fn on_tape(ui: &Ui, session: &Session, rect: Rect, x: impl Fn(usize) -> f32) {
    let half = (x(1) - x(0)) / 2.0;
    let gaps = session.analysis().gaps.iter();
    let spans = gaps.map(|gap| (x(gap.first) - half, x(gap.last) + half));
    stripes(ui, rect.shrink(1.0), spans);
}

/// Stripes over each gap on the graph, and a hollow point for each estimate, so that
/// nobody takes one for a point that was measured.
pub fn on_graph(ui: &Ui, graph: &Graph, transform: &PlotTransform) {
    let x = |t: f64| transform.position_from_point(&PlotPoint::new(t, 0.0)).x;
    let spans = graph.gaps.iter().map(|(from, to)| (x(*from), x(*to)));
    stripes(ui, *transform.frame(), spans);
    let painter = ui.painter_at(*transform.frame());
    let stroke = Stroke::new(1.5, palette(ui).data);
    for dot in &graph.estimates {
        let at = transform.position_from_point(&PlotPoint::new(dot.time, dot.value));
        painter.circle(at, 3.5, palette(ui).card, stroke);
    }
}

/// Told apart by their shape, so that they need no colour.
fn stripes(ui: &Ui, rect: Rect, spans: impl Iterator<Item = (f32, f32)>) {
    let painter = ui.painter_at(rect);
    let stroke = Stroke::new(1.0, palette(ui).weak.gamma_multiply(0.7));
    let mut end = f32::NEG_INFINITY;
    for (from, to) in spans {
        // On a long clip many gaps share a place.
        let (from, to) = (from.max(end), to.max(from + 2.0));
        if to - end < 1.0 {
            continue;
        }
        end = to;
        let span = Rect::from_x_y_ranges(from..=to, rect.y_range());
        slanted(&painter, span, stroke);
    }
}

/// Slanted lines that go on from one span to the next.
fn slanted(painter: &Painter, span: Rect, stroke: Stroke) {
    let painter = painter.with_clip_rect(span.intersect(painter.clip_rect()));
    let height = span.height();
    let mut x = ((span.left() - height) / APART).floor() * APART;
    while x < span.right() {
        let ends = [pos2(x, span.bottom()), pos2(x + height, span.top())];
        painter.line_segment(ends, stroke);
        x += APART;
    }
}

/// How far off each estimate could be.
pub fn bars(plot: &mut PlotUi<'_>, estimates: &[Dot], colour: Color32) {
    for dot in estimates {
        let (low, high) = dot.interval();
        let bar = Line::new("95 % interval", vec![[dot.time, low], [dot.time, high]]);
        plot.line(bar.color(colour).width(1.0).allow_hover(false));
    }
}

const HOLLOW: &str = "Hollow points are estimates, not measurements.";

/// The way to the list of gaps, and what its estimates are while any are drawn. There only
/// if there is a gap.
pub fn below(ui: &mut Ui, session: &mut Session) {
    let text = match session.analysis().gaps.len() {
        0 => return,
        1 => "See 1 gap".into(),
        n => format!("See {n} gaps"),
    };
    let button = Button::new(RichText::new(text).small());
    let button = ui
        .add_enabled(session.is_settled(), button)
        .on_hover_text("Some frames have no point. See which, and estimate short gaps.");
    if button.clicked() {
        session.pick_up(KEY);
    }
    // Estimates have no speed to draw.
    if session.kind() == Kind::Position && session.estimates().next().is_some() {
        ui.label(RichText::new(HOLLOW).small());
    }
}
