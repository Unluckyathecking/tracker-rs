//! A small graph of the points beside the gaps and the estimates in them.

use super::model::Gap;
use super::{Looked, estimates};
use crate::model::Session;
use crate::ui::Along;
use crate::ui::theme::palette;
use eframe::egui::{Color32, Ui, vec2};
use egui_plot::{Plot, PlotPoints, Points, Span};
use tracker_core::analysis::{Quantity, Row};

/// Of all points, or a long clip would be slow to draw.
const MOST_POINTS: usize = 5000;

/// Points are full and estimates hollow. The gaps are shaded.
pub fn show(ui: &mut Ui, session: &Session, gaps: &[Gap], looked: &Looked, height: f32) {
    let analysis = session.analysis();
    // The one that is on the large graph, if that is a place.
    let quantity = match session.graph().symbol {
        "x" => Quantity::X,
        _ => Quantity::Y,
    };
    let every = analysis.rows.len().div_ceil(MOST_POINTS).max(1);
    let point = |row: &Row| {
        let value = analysis.value(row, quantity)?.value;
        Some([row.state.time, value])
    };
    let dots: Vec<[f64; 2]> = analysis
        .rows
        .iter()
        .step_by(every)
        .filter_map(point)
        .collect();
    let guesses: Vec<[f64; 2]> = estimates(looked)
        .map(|place| {
            let value = match quantity {
                Quantity::X => place.at.x,
                _ => place.at.y,
            };
            [place.at.time, value.value]
        })
        .collect();
    let time = |frame: usize| {
        let at = analysis.rows.binary_search_by_key(&frame, |row| row.frame);
        at.ok().map(|at| analysis.rows[at].state.time)
    };
    let p = palette(ui);
    let across = ("Time", Along::time());
    let up = (quantity.symbol(), Along::new(&analysis.unit, 0.0));
    let plot = Along::small(Plot::new("gaps"), across, up)
        .height(height)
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
        for gap in gaps {
            if let (Some(from), Some(to)) = (time(gap.after), time(gap.before)) {
                let span = Span::new("", from..=to);
                plot.span(span.fill(p.now.gamma_multiply(0.2)).border_width(0.0));
            }
        }
        let dots = Points::new("", PlotPoints::from(dots));
        plot.points(dots.radius(2.0).color(p.data));
        let rings = |radius: f32, colour: Color32| {
            Points::new("", PlotPoints::from(guesses.clone()))
                .radius(radius)
                .color(colour)
        };
        plot.points(rings(4.5, p.ink));
        plot.points(rings(3.0, p.card));
    });
    let name = format!("Small graph of {} with the gaps", quantity.symbol());
    shown.response.accessible_name(name);
}
