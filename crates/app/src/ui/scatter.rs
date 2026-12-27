//! A graph of any quantity against any other: its axes, and how sure each point is both ways.
//! What else is on it is up to the tool that shows it.

use super::chart::{is_clear_of_ends, number, steps};
use super::theme::palette;
use crate::model::Axis;
use eframe::egui::{Color32, Rangef, RichText, Ui, vec2};
use egui_plot::{Arrows, AxisHints, Plot, PlotPoints, PlotResponse, PlotUi, uniform_grid_spacer};

/// A point as it is drawn, in the numbers along the axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub at: [f64; 2],
    /// Half of its ± along each axis, if it has one.
    pub halves: [Option<f64>; 2],
}

/// The axes of a graph and what they have to have room for.
pub struct Scatter<'a> {
    /// Not the same as that of any other graph.
    pub id: &'static str,
    pub across: &'a Axis,
    pub up: &'a Axis,
    pub points: &'a [Placed],
    pub height: f32,
}

impl Scatter<'_> {
    /// Draw the axes and each ± in this colour, and what `draw` adds over them.
    pub fn show(
        &self,
        ui: &mut Ui,
        colour: Color32,
        draw: impl FnOnce(&mut PlotUi<'_>),
    ) -> PlotResponse<()> {
        let p = palette(ui);
        let room = vec2(ui.available_width(), self.height);
        let words = |axis: &Axis, room: f32| {
            // Letters are about this wide.
            let full = axis.label();
            let fits = 7.0 * full.chars().count() as f32 <= room;
            let text = if fits { full } else { axis.short_label() };
            RichText::new(text).size(13.0).color(p.ink)
        };
        let [x_ends, y_ends] = [0, 1].map(|side| self.ends(side));
        let plot = Plot::new(self.id)
            .height(self.height)
            .min_size(vec2(64.0, 20.0))
            .custom_x_axes(vec![
                AxisHints::new_x()
                    .label(words(self.across, room.x - 60.0))
                    .formatter(move |mark, range| {
                        let text = number(mark.value, mark.step_size);
                        let half = 1.0 + 3.7 * text.chars().count() as f32;
                        let fits = is_clear_of_ends(mark.value, range, half / room.x);
                        if fits { text } else { String::new() }
                    })
                    .label_spacing(Rangef::new(32.0, 44.0)),
            ])
            .custom_y_axes(vec![
                AxisHints::new_y()
                    .label(words(self.up, room.y - 50.0))
                    .formatter(move |mark, range| {
                        let text = number(mark.value, mark.step_size);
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
        plot.show(ui, |plot| {
            let [from, to] = self.bars();
            let bars = Arrows::new("±", from, to).tip_length(0.0);
            plot.arrows(bars.color(colour).allow_hover(false));
            draw(plot);
        })
    }

    /// How far the points reach along one of the axes, with their ±.
    pub fn ends(&self, side: usize) -> [f64; 2] {
        self.points
            .iter()
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], point| {
                let (value, half) = (point.at[side], point.halves[side].unwrap_or(0.0));
                [low.min(value - half), high.max(value + half)]
            })
    }

    /// From one end of each ± to the other.
    fn bars(&self) -> [PlotPoints<'static>; 2] {
        // More would be slow to draw, and they lie over each other anyway.
        const MOST: usize = 5000;
        let every = self.points.len().div_ceil(MOST).max(1);
        let mut from_to = [Vec::new(), Vec::new()];
        for point in self.points.iter().step_by(every) {
            let [x, y] = point.at;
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
}
