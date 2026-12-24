//! The graph, and what to draw on it.

use super::results;
use super::screen::Screen;
use super::theme::{is_short, palette};
use super::to_check;
use super::units;
use super::widgets::{Handle, arrows, fits, handle, keep_arrows};
use crate::model::{Dot, End, Graph, Kind, Session};
use eframe::egui::{
    CentralPanel, Color32, ComboBox, FontId, Frame, Margin, Panel, Rangef, RichText, Role, Shape,
    Stroke, Ui, WidgetInfo, pos2, vec2,
};
use egui_plot::{
    AxisHints, FilledArea, Line, MarkerShape, Plot, PlotPoint, PlotPoints, PlotResponse,
    PlotTransform, PlotUi, Points, VLine, uniform_grid_spacer,
};
use std::ops::{Range, RangeInclusive};

pub fn show(ui: &mut Ui, session: &mut Session, screen: &mut Screen) {
    let graph = session.graph();
    let shown = screen.shown();
    let now = graph.dots.iter().find(|d| Some(d.frame) == shown).copied();
    ui.horizontal(|ui| {
        choose(ui, session);
        readout(ui, session, &graph, now);
    });
    let short = is_short(ui);
    let room = ui.available_height();
    Panel::bottom("results")
        .frame(Frame::new().inner_margin(Margin {
            top: if short { 2 } else { 6 },
            ..Margin::ZERO
        }))
        .show_separator_line(false)
        .show(ui, |ui| results::show(ui, session, screen, room));
    CentralPanel::no_frame().show(ui, |ui| {
        // One point has no scale to draw it to.
        if graph.dots.len() < 2 {
            let few = match session.drawn_column() {
                Some(_) => "The tool has no more than one value for these points.",
                None => "The graph starts after a few points.",
            };
            ui.label(session.problem().unwrap_or(few));
            return;
        }
        let plot = plot(ui, &graph, now);
        to_check::key(ui, &graph, &plot.transform, session.to_check_on_graph());
        point(ui, session, &graph, &plot);
        stretch(ui, session, &plot.transform);
        units::beside_axes(ui, session, *plot.transform.frame());
    });
}

fn choose(ui: &mut Ui, session: &mut Session) {
    let column = session.drawn_column().map(|(name, _)| name);
    let is_motion = column.is_none();
    let now = column.clone().unwrap_or(session.kind().name().into());
    let combo = ComboBox::from_id_salt("quantity").selected_text(now);
    let combo = combo.show_ui(ui, |ui| {
        for kind in Kind::ALL {
            let is_drawn = is_motion && kind == session.kind();
            if ui.selectable_label(is_drawn, kind.name()).clicked() && !is_drawn {
                session.draw(kind, session.way());
            }
        }
        for name in session.column_names() {
            let is_drawn = column.as_ref() == Some(&name);
            if ui.selectable_label(is_drawn, &name).clicked() {
                session.draw_column(&name);
            }
        }
    });
    combo.response.accessible_name("What to draw");
    // A column from a tool has no direction to choose.
    if session.drawn_column().is_none() {
        direction(ui, session);
    }
}

fn direction(ui: &mut Ui, session: &mut Session) {
    let (kind, mut way) = (session.kind(), session.way());
    let combo = ComboBox::from_id_salt("direction").selected_text(way.name());
    let combo = combo.show_ui(ui, |ui| {
        for w in kind.ways() {
            ui.selectable_value(&mut way, *w, w.name());
        }
    });
    combo.response.accessible_name("Direction");
    if way != session.way() {
        session.draw(kind, way);
    }
}

/// The time and value at the frame on show, or as much of it as there is room for.
/// The time is beside the tape as well, and the menus say what the value is of.
fn readout(ui: &mut Ui, session: &Session, graph: &Graph, now: Option<Dot>) {
    let all = match now {
        Some(dot) => {
            let value = graph.told(&dot);
            let named = format!("{} = {value}", graph.symbol);
            let time = session.clock(dot.frame);
            [format!("t = {time}, {named}"), named, value]
        }
        None => ["No point in this frame", "No point here", "No point"].map(String::from),
    };
    let font = FontId::proportional(13.0);
    let room = ui.available_width();
    let fitting = all.iter().find(|text| fits(ui, text, font.clone(), room));
    let text = fitting.unwrap_or(&all[2]);
    ui.label(RichText::new(text).font(font).color(palette(ui).ink));
}

fn plot(ui: &mut Ui, graph: &Graph, now: Option<Dot>) -> PlotResponse<()> {
    let p = palette(ui);
    let words = |text: String| RichText::new(text).size(13.0).color(p.ink);
    // The full words need this much height, turned on their side.
    let across = if ui.available_height() > 190.0 || graph.unit.is_empty() {
        graph.label.clone()
    } else {
        format!("{} ({})", graph.symbol, graph.unit)
    };
    let room = ui.available_size();
    let time = AxisHints::new_x()
        .label(words("Time (s)".into()))
        .formatter(move |mark, range| {
            let text = number(mark.value, mark.step_size);
            let half = 1.0 + 3.7 * text.chars().count() as f32;
            let fits = is_clear_of_ends(mark.value, range, half / room.x);
            if fits { text } else { String::new() }
        })
        .label_spacing(Rangef::new(32.0, 44.0));
    let value = AxisHints::new_y()
        .label(words(across))
        .formatter(move |mark, range| {
            let fits = is_clear_of_ends(mark.value, range, 10.0 / room.y);
            if fits {
                number(mark.value, mark.step_size)
            } else {
                String::new()
            }
        })
        .label_spacing(Rangef::new(16.0, 22.0));
    Plot::new("graph")
        .custom_x_axes(vec![time])
        .custom_y_axes(vec![value])
        .x_grid_spacer(uniform_grid_spacer(|grid| steps(4.5 * grid.base_step_size)))
        .y_grid_spacer(uniform_grid_spacer(|grid| steps(2.5 * grid.base_step_size)))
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
        .label_formatter(|_| None)
        .show(ui, |plot| draw(plot, graph, now, p.data, p.fit, p.now))
}

/// Round steps between the lines, at least this far apart, so that each has room
/// for its number.
fn steps(least: f64) -> [f64; 3] {
    let least = least.max(1e-12);
    let ten = 10f64.powf(least.log10().floor());
    let round = [1.0, 2.0, 5.0, 10.0].map(|by| by * ten);
    let step = round.into_iter().find(|step| *step >= least);
    let step = step.unwrap_or(10.0 * ten);
    [step, 10.0 * step, 100.0 * step]
}

/// A number for a line, with as many decimals as the step between lines needs.
fn number(value: f64, step: f64) -> String {
    let digits = (-step.log10().floor()).clamp(0.0, 12.0) as usize;
    let text = format!("{value:.digits$}");
    let text = match text.split_once('.') {
        Some(_) => text.trim_end_matches('0').trim_end_matches('.'),
        None => &text,
    };
    if text == "-0" {
        "0".into()
    } else {
        text.replace('-', "−")
    }
}

/// Whether a number that takes up this part of the axis on each side of its line
/// can be drawn whole.
fn is_clear_of_ends(value: f64, range: &RangeInclusive<f64>, part: f32) -> bool {
    let margin = f64::from(part) * (range.end() - range.start());
    (range.start() + margin..=range.end() - margin).contains(&value)
}

/// Where points follow each other closely enough to draw something between them.
/// Nobody knows how the object moved in a gap.
fn unbroken(times: &[f64]) -> Vec<Range<usize>> {
    let steps: Vec<f64> = times.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let mut sorted = steps.clone();
    sorted.sort_by(f64::total_cmp);
    let usual = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    let gaps = (0..steps.len()).filter(|&i| steps[i] > 3.0 * usual);
    let ends: Vec<usize> = gaps.map(|i| i + 1).chain([times.len()]).collect();
    let starts = [0].into_iter().chain(ends.iter().copied());
    starts.zip(&ends).map(|(from, to)| from..*to).collect()
}

fn draw(
    plot: &mut PlotUi<'_>,
    graph: &Graph,
    now: Option<Dot>,
    data: Color32,
    fit: Color32,
    current: Color32,
) {
    let times: Vec<f64> = graph.dots.iter().map(|d| d.time).collect();
    let (low, high): (Vec<f64>, Vec<f64>) = graph.dots.iter().map(Dot::interval).unzip();
    // Thinner than a pixel it only leaves specks.
    let per_unit = plot.transform().dpos_dvalue_y().abs();
    let widest = low.iter().zip(&high).map(|(a, b)| b - a);
    if widest.fold(0.0, f64::max) * per_unit > 1.0 {
        for part in unbroken(&times) {
            let (low, high) = (&low[part.clone()], &high[part.clone()]);
            plot.add(
                FilledArea::new("95 % interval", &times[part], low, high)
                    .fill_color(data.gamma_multiply(0.22))
                    .allow_hover(false),
            );
        }
    }
    if let Some(now) = now {
        let line = VLine::new("now", now.time).color(current).width(1.5);
        plot.vline(line.allow_hover(false));
    }
    if !graph.curve.is_empty() {
        let line = Line::new("best fit", graph.curve.clone());
        plot.line(line.color(fit).width(2.0).allow_hover(false));
    }
    for shape in [MarkerShape::Circle, MarkerShape::Square, MarkerShape::Up] {
        let dots = graph.dots.iter().filter(|d| sign(d) == shape);
        let dots: PlotPoints<'_> = dots.map(|d| [d.time, d.value]).collect();
        let to_check = shape == MarkerShape::Up;
        let points = Points::new("points", dots)
            .shape(shape)
            .radius(if to_check { 5.5 } else { 3.0 })
            .filled(!to_check)
            .color(data);
        plot.points(points.allow_hover(false));
    }
    if let Some(now) = now {
        let point = Points::new("now", [now.time, now.value]).radius(6.0);
        plot.points(point.filled(false).color(current).allow_hover(false));
    }
}

/// A point to check has the same sign as on the video.
fn sign(dot: &Dot) -> MarkerShape {
    match dot {
        Dot { to_check: true, .. } => MarkerShape::Up,
        Dot { by_hand: true, .. } => MarkerShape::Square,
        _ => MarkerShape::Circle,
    }
}

/// Go to the point that was clicked, or along with a drag.
fn point(ui: &Ui, session: &mut Session, graph: &Graph, plot: &PlotResponse<()>) {
    let response = &plot.response;
    let to_check = match session.to_check_on_graph() {
        0 => String::new(),
        n => format!(", {n} to check"),
    };
    let name = format!(
        "Graph of {} against time, {} points{to_check}",
        graph.label,
        graph.dots.len()
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, &name));
    if !session.is_settled() {
        return;
    }
    if let Some(at) = response.interact_pointer_pos() {
        session.show_time(plot.transform.value_from_position(at).x);
    }
    if response.has_focus() {
        keep_arrows(ui, response.id);
        if let Some(by) = arrows(ui) {
            session.step_by((by.x - by.y) as isize);
        }
    }
}

/// Handles for the part of the motion that the curve is fitted to.
fn stretch(ui: &Ui, session: &mut Session, transform: &PlotTransform) {
    if !session.is_settled() {
        return;
    }
    let Some((from, to)) = session.fitted_stretch() else {
        return;
    };
    let frame = *transform.frame();
    let x = |t: f64| transform.position_from_point(&PlotPoint::new(t, 0.0)).x;
    let colour = palette(ui).fit;
    for (end, name, t) in [
        (End::First, "Start of the fitted part", from),
        (End::Second, "End of the fitted part", to),
    ] {
        // At the top, clear of the numbers on the axis.
        let at = pos2(x(t), frame.top() + 10.0);
        let line = [pos2(at.x, frame.top()), pos2(at.x, frame.bottom())];
        let stroke = Stroke::new(1.0, colour);
        ui.painter()
            .extend(Shape::dashed_line(&line, stroke, 4.0, 4.0));
        let handle = handle(ui, at, name, 1.0);
        handle.paint(ui, at, colour);
        if let Some(by) = handle.moved {
            if handle.response.dragged() {
                // The handle itself only goes from point to point, so a small movement
                // from there would be lost.
                if let Some(pointer) = handle.response.interact_pointer_pos() {
                    session.move_stretch(end, transform.value_from_position(pointer).x);
                }
            } else {
                session.step_stretch(end, (by.x - by.y) as isize);
            }
        }
        finish(session, handle);
    }
}

fn finish(session: &mut Session, handle: Handle) {
    if handle.is_let_go() {
        session.settle();
    }
    handle
        .response
        .on_hover_text("Drag to fit only part of the motion.");
}

#[cfg(test)]
mod tests {
    use super::{is_clear_of_ends, number, steps, unbroken};

    #[test]
    fn numbers_on_the_axes_are_those_of_their_lines() {
        let all = [
            (0.5, 0.5, "0.5"),
            (1.0, 0.2, "1"),
            (-0.15, 0.05, "−0.15"),
            (0.30000000000000004, 0.1, "0.3"),
            (-0.0, 0.5, "0"),
            (300.0, 100.0, "300"),
        ];
        for (value, step, text) in all {
            assert_eq!(number(value, step), text);
        }
    }

    /// Both axes write their numbers this way.
    #[test]
    fn no_two_lines_next_to_each_other_have_the_same_number() {
        for power in -9..9 {
            for digit in [1.0, 1.7, 3.3, 6.1, 9.9] {
                let [step, ..] = steps(digit * 10f64.powi(power));
                for line in -30..30 {
                    let [this, next] = [line, line + 1].map(|n| number(f64::from(n) * step, step));
                    assert_ne!(this, next, "{step} apart");
                }
            }
        }
    }

    #[test]
    fn a_number_that_would_be_cut_off_is_left_out() {
        let range = 0.0..=1.0;
        let clear =
            [0.0, 0.04, 0.05, 0.5, 0.95, 0.96, 1.0].map(|v| is_clear_of_ends(v, &range, 0.045));
        assert_eq!(clear, [false, false, true, true, true, false, false]);
    }

    #[test]
    fn nothing_is_drawn_across_a_gap() {
        let times = [0.0, 0.1, 0.2, 0.4, 0.5, 0.9, 1.0];
        let parts = |times: &[f64]| -> Vec<(usize, usize)> {
            let parts = unbroken(times).into_iter();
            parts.map(|part| (part.start, part.end)).collect()
        };
        assert_eq!(parts(&times), [(0, 5), (5, 7)]);
        assert_eq!(parts(&times[..3]), [(0, 3)]);
        assert_eq!(parts(&times[..1]), [(0, 1)]);
    }

    #[test]
    fn lines_are_a_round_step_apart() {
        for (least, step) in [(0.03, 0.05), (1.0, 1.0), (1.2, 2.0), (70.0, 100.0)] {
            let [first, second, _] = steps(least);
            assert!((first / step - 1.0).abs() < 1e-9, "{least}: {first}");
            assert!((second / step - 10.0).abs() < 1e-9);
        }
    }
}
