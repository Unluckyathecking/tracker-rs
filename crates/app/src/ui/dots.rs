//! The points of every object on the graph.

use super::chart::unbroken;
use super::looks;
use crate::model::{Dot, Graph, Listed};
use eframe::egui::{Color32, Pos2};
use egui_plot::{FilledArea, PlotPoint, PlotPoints, PlotTransform, PlotUi, Points};

/// What is drawn of an object that is not chosen.
pub struct Others {
    pub place: usize,
    pub look: usize,
    pub dots: Vec<Dot>,
}

impl From<(&Listed, Vec<Dot>)> for Others {
    fn from((object, dots): (&Listed, Vec<Dot>)) -> Self {
        Self {
            place: object.place,
            look: object.look,
            dots,
        }
    }
}

/// How sure each value is.
pub fn band(plot: &mut PlotUi<'_>, dots: &[Dot], colour: Color32) {
    let _lab = crate::lab::time("ui bands");
    let times: Vec<f64> = dots.iter().map(|d| d.time).collect();
    let (low, high): (Vec<f64>, Vec<f64>) = dots.iter().map(Dot::interval).unzip();
    // Thinner than a pixel it only leaves specks.
    let per_unit = plot.transform().dpos_dvalue_y().abs();
    let widest = low.iter().zip(&high).map(|(a, b)| b - a);
    if widest.fold(0.0, f64::max) * per_unit > 1.0 {
        for part in unbroken(&times) {
            let (low, high) = (&low[part.clone()], &high[part.clone()]);
            plot.add(
                FilledArea::new("95 % interval", &times[part], low, high)
                    .fill_color(colour.gamma_multiply(0.22))
                    .allow_hover(false),
            );
        }
    }
}

pub fn points(plot: &mut PlotUi<'_>, dots: &[Dot], look: usize, colour: Color32) {
    let _lab = crate::lab::time("ui points");
    for by_hand in [false, true] {
        let dots = dots.iter().filter(|d| d.by_hand == by_hand);
        let dots: PlotPoints<'_> = dots.map(|d| [d.time, d.value]).collect();
        let points = Points::new("points", dots)
            .shape(looks::marker(look, by_hand))
            .radius(3.0)
            .color(colour);
        plot.points(points.allow_hover(false));
    }
}

/// The object whose point was clicked, if that is not the chosen one.
pub fn nearest_other(
    graph: &Graph,
    others: &[Others],
    transform: &PlotTransform,
    at: Pos2,
) -> Option<usize> {
    const NEAR: f32 = 10.0;
    let away = |dots: &[Dot]| {
        let places = dots.iter().map(|d| PlotPoint::new(d.time, d.value));
        let away = places.map(|p| transform.position_from_point(&p).distance(at));
        away.fold(f32::INFINITY, f32::min)
    };
    let others = others.iter().map(|other| (other.place, away(&other.dots)));
    let (place, nearest) = others.min_by(|a, b| a.1.total_cmp(&b.1))?;
    (nearest < NEAR && nearest < away(&graph.dots)).then_some(place)
}
