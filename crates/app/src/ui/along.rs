//! What stands in the panel of a tool that reads the light along a line: a small graph to
//! look at, and what can be chosen.

use super::Along;
use super::theme::{is_short, is_small};
use eframe::egui::{Color32, ComboBox, DragValue, Rangef, Ui, vec2};
use egui_plot::{AxisHints, GridInput, GridMark, Plot, PlotResponse, PlotUi, Points};
use std::cell::RefCell;
use tracker_core::light::Channel;
use tracker_core::notation::{number, written};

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

/// `across` and `up` name the axes. The numbers along the bottom are as they were chosen.
pub fn small_graph(
    ui: &mut Ui,
    id: &str,
    height: f32,
    ((name, across), up): ((&str, Along), &str),
    draw: impl FnOnce(&mut PlotUi<'_>),
) -> PlotResponse<()> {
    let light = Along::new("", 0.0);
    Plot::new(id)
        .height(height)
        .custom_x_axes(vec![
            across
                .clone()
                .on(AxisHints::new_x())
                .label(across.label(name))
                .label_spacing(Rangef::new(16.0, 32.0)),
        ])
        .x_grid_spacer(move |seen| across.marks(seen, marks))
        .custom_y_axes(vec![light.on(AxisHints::new_y()).label(up)])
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
pub fn at_limits(plot: &mut PlotUi<'_>, points: Vec<[f64; 2]>, colour: Color32) {
    plot.points(Points::new("", points).radius(2.5).color(colour));
}

/// How high it may be, for the rest to have room.
pub fn small_graph_height(ui: &Ui) -> f32 {
    if is_small(ui) {
        110.0
    } else if is_short(ui) {
        130.0
    } else {
        210.0
    }
}

/// Which colour to look at. Returns another, if one was chosen.
pub fn choose_colour(ui: &mut Ui, id: &str, colour: Channel) -> Option<Channel> {
    let mut chosen = colour;
    ui.horizontal(|ui| {
        ui.label("Look at");
        let menu = ComboBox::from_id_salt(id)
            .selected_text(colour.name())
            .show_ui(ui, |ui| {
                for colour in Channel::ALL {
                    ui.selectable_value(&mut chosen, colour, colour.name());
                }
            });
        menu.response.accessible_name("Colour to look at");
    });
    (chosen != colour).then_some(chosen)
}

/// How far to average across a line. Returns another width, or what to say about what was
/// typed, and whether that is the end of the change: a drag is one step to undo, however long
/// it is.
pub fn choose_width(ui: &mut Ui, now: f64, widest: f64) -> (Result<Option<f64>, String>, bool) {
    let mut width = now;
    let typed = RefCell::new(None);
    let field = ui.horizontal(|ui| {
        let label = ui.label("Average over");
        let field = DragValue::new(&mut width)
            .range(1.0..=widest)
            .speed(0.2)
            .max_decimals(1)
            .update_while_editing(false)
            .custom_formatter(|width, places| {
                written(&eframe::emath::format_with_decimals_in_range(width, places))
            })
            .custom_parser(|text| {
                let read = number(text);
                typed.replace(Some(read.clone()));
                read.ok()
            })
            .suffix(" pixels across");
        ui.add(field).labelled_by(label.id)
    });
    let field = field.inner;
    let is_new = width != now;
    let is_done = field.drag_stopped() || (is_new && !field.dragged());
    let width = match typed.take() {
        Some(Err(why)) => Err(why),
        // Even if it is as it was, what was said about another one is over.
        Some(Ok(_)) => Ok(Some(width)),
        None => Ok(is_new.then_some(width)),
    };
    (width, is_done)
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
