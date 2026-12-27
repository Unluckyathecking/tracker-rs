//! The small graph of strength against frequency.

use super::words::hertz;
use super::work::Found;
use crate::ui::Along;
use crate::ui::theme::palette;
use eframe::egui::{Align2, RichText, Ui, vec2};
use egui_plot::{AxisHints, GridMark, Line, Plot, PlotPoint, PlotPoints, Points, Text};
use tracker_core::spectrum::Strength;

/// More of them would lie on one another.
const PIECES: usize = 600;

/// The fastest frequency to draw, so that what was found is not all at one end. A clip at 240
/// pictures a second shows up to 120 Hz, and a pendulum has less than one.
pub fn end(found: &Found, is_whole: bool) -> f64 {
    const ROOM: f64 = 3.0;
    /// Of the smallest difference in frequency that can be seen.
    const LEAST: f64 = 12.0;
    let all = found.limits.fastest;
    let highest = found.waves.iter().map(|wave| wave.frequency.value);
    match highest.reduce(f64::max) {
        Some(highest) if !is_whole => {
            let end = (ROOM * highest).max(LEAST * found.limits.finest);
            // A little more is no reason for another view.
            if end < 0.8 * all { end } else { all }
        }
        _ => all,
    }
}

/// The curve up to `end`, with the highest point of each piece, so that no peak is lost.
pub fn line(curve: &[Strength], end: f64) -> Vec<[f64; 2]> {
    let shown = curve.partition_point(|at| at.frequency <= end);
    let pieces = curve[..shown].chunks(shown.div_ceil(PIECES).max(1));
    let highest = pieces.filter_map(|piece| {
        let highest = piece
            .iter()
            .max_by(|a, b| a.amplitude.total_cmp(&b.amplitude))?;
        Some([highest.frequency, highest.amplitude])
    });
    highest.collect()
}

/// How high the curve is at this frequency.
fn height(curve: &[Strength], frequency: f64) -> f64 {
    let after = curve.partition_point(|at| at.frequency < frequency);
    let around = after.saturating_sub(1)..(after + 1).min(curve.len());
    let heights = curve[around].iter().map(|at| at.amplitude);
    heights.fold(0.0, f64::max)
}

/// Some five of them, at round numbers. The usual ones have too few numbers in a graph as
/// narrow as this.
fn ticks(end: f64) -> Vec<GridMark> {
    let least = end / 6.0;
    let ten = 10_f64.powf(least.log10().floor());
    let steps = [1.0, 2.0, 5.0, 10.0].map(|times| times * ten);
    let step = steps.into_iter().find(|step| *step >= least);
    let step = step.unwrap_or(least);
    let marks = (0..=6).map(|k| f64::from(k) * step);
    let marks = marks.filter(|value| *value <= end);
    let marks = marks.map(|value| GridMark {
        value,
        step_size: step,
    });
    marks.collect()
}

pub fn show(ui: &mut Ui, found: &Found, unit: &str, is_whole: bool, height_of_all: f32) {
    let end = end(found, is_whole);
    let p = palette(ui);
    let words = |text: String| RichText::new(text).size(13.0).color(p.ink);
    let line = line(&found.curve, end);
    let highest = line.iter().map(|at| at[1]).fold(0.0, f64::max);
    let marks = found.waves.iter().enumerate();
    let marks = marks.filter(|(_, wave)| wave.frequency.value <= end);
    let marks: Vec<(usize, PlotPoint)> = marks
        .map(|(k, wave)| {
            let at = wave.frequency.value;
            // A weak wave may lie among the ripples beside a strong one, which are higher.
            let top = height(&found.curve, at).min(wave.amplitude.value);
            (k + 1, PlotPoint::new(at, top))
        })
        .collect();
    let across = Along::new("Hz", 0.0)
        .on(AxisHints::new_x())
        .label(words("Frequency (Hz)".into()))
        // The ticks are never close together.
        .label_spacing(1.0..=2.0);
    let up = Along::new(unit, highest);
    let strength = up.label("Strength");
    let plot = Plot::new("frequencies")
        .height(height_of_all)
        .custom_x_axes(vec![across])
        .x_grid_spacer(move |_| ticks(end))
        .custom_y_axes(vec![up.on(AxisHints::new_y()).label(words(strength))])
        .include_x(0.0)
        .include_x(end)
        .include_y(0.0)
        // Room for the numbers over the peaks.
        .include_y(1.25 * highest)
        .grid_color(p.line)
        .allow_zoom(false)
        .allow_drag(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .allow_axis_zoom_drag(false)
        .show_crosshair(false)
        .set_margin_fraction(vec2(0.02, 0.0))
        .label_formatter(|_| None);
    let shown = plot.show(ui, |plot| {
        plot.line(
            Line::new("", PlotPoints::from(line))
                .color(p.data)
                .width(1.8),
        );
        for (number, at) in &marks {
            let dot = Points::new("", PlotPoints::from(vec![[at.x, at.y]]));
            plot.points(dot.radius(3.5).color(p.fit));
            let number = RichText::new(number.to_string()).size(14.0).strong();
            // A little above the dot.
            let above = PlotPoint::new(at.x, at.y + 0.03 * highest);
            let text = Text::new("", above, number.color(p.ink));
            plot.text(text.anchor(Align2::CENTER_BOTTOM));
        }
    });
    let name = format!(
        "Small graph of strength against frequency, up to {}",
        hertz(end)
    );
    shown.response.accessible_name(name);
}
