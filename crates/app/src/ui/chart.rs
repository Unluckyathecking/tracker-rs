//! The graph, and what to draw on it.

use super::results;
use super::screen::Screen;
use super::theme::{is_short, palette};
use super::to_check;
use super::units;
use super::widgets::{Handle, arrows, fits, handle, keep_arrows};
use super::{looks, objects};
use crate::model::{Dot, End, Graph, Kind, Listed, Session, told};
use eframe::egui::{
    CentralPanel, Color32, ComboBox, FontId, Frame, Margin, Panel, Pos2, Rangef, RichText, Role,
    Shape, Stroke, Ui, WidgetInfo, pos2, vec2,
};
use egui_plot::{
    AxisHints, FilledArea, Line, MarkerShape, Plot, PlotPoint, PlotPoints, PlotResponse,
    PlotTransform, PlotUi, Points, VLine, uniform_grid_spacer,
};
use std::ops::{Range, RangeInclusive};
use tracker_core::geom::Measured;

pub fn show(ui: &mut Ui, session: &mut Session, screen: &mut Screen) {
    let graph = session.graph();
    let shown = screen.shown();
    let now = graph.dots.iter().find(|d| Some(d.frame) == shown).copied();
    objects::row(ui, session);
    let is_narrow = objects::is_narrow(ui);
    ui.horizontal(|ui| {
        choose(ui, session);
        if !is_narrow {
            objects::add_to_one(ui, session, true);
        }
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
        let others = session.other_dots();
        let others: Vec<Others> = others.into_iter().map(Others::from).collect();
        // One point has no scale to draw it to.
        if graph.dots.len() < 2 && others.iter().all(|other| other.dots.len() < 2) {
            let why = session
                .problem()
                .unwrap_or("The graph starts after a few points.");
            ui.label(why);
            return;
        }
        let look = session.chosen_object().look;
        let plot = plot(ui, &graph, &others, look, now);
        let others_dots = others.iter().flat_map(|other| &other.dots);
        let all: Vec<Dot> = graph.dots.iter().chain(others_dots).copied().collect();
        to_check::key(ui, &all, &plot.transform);
        point(ui, session, &graph, &others, &plot);
        stretch(ui, session, &plot.transform);
        units::beside_axes(ui, session, *plot.transform.frame());
    });
}

fn choose(ui: &mut Ui, session: &mut Session) {
    let (mut kind, mut way) = (session.kind(), session.way());
    let combo = ComboBox::from_id_salt("quantity").selected_text(kind.name());
    let combo = combo.show_ui(ui, |ui| {
        for k in Kind::ALL {
            ui.selectable_value(&mut kind, k, k.name());
        }
    });
    combo.response.accessible_name("What to draw");
    let combo = ComboBox::from_id_salt("direction").selected_text(way.name());
    let combo = combo.show_ui(ui, |ui| {
        for w in kind.ways() {
            ui.selectable_value(&mut way, *w, w.name());
        }
    });
    combo.response.accessible_name("Direction");
    if (kind, way) != (session.kind(), session.way()) {
        session.draw(kind, way);
    }
}

/// The time and value at the frame on show, or as much of it as there is room for.
/// The time is beside the tape as well, and the menus say what the value is of.
fn readout(ui: &mut Ui, session: &Session, graph: &Graph, now: Option<Dot>) {
    let all = match now {
        Some(Dot {
            frame,
            value,
            sigma,
            ..
        }) => {
            let value = told(Measured { value, sigma }, &graph.unit);
            let named = format!("{} = {value}", graph.symbol);
            let time = session.clock(frame);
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

fn plot(
    ui: &mut Ui,
    graph: &Graph,
    others: &[Others],
    look: usize,
    now: Option<Dot>,
) -> PlotResponse<()> {
    let p = palette(ui);
    let colours = looks::colours(ui);
    let words = |text: String| RichText::new(text).size(13.0).color(p.ink);
    // The full words need this much height, turned on their side.
    let across = if ui.available_height() > 190.0 {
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
        .show(ui, |plot| {
            for other in others {
                band(plot, &other.dots, colours[other.look]);
                points(plot, &other.dots, other.look, colours[other.look]);
            }
            draw(plot, graph, now, look, [colours[look], p.fit, p.now]);
        })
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

/// What is drawn of an object that is not chosen.
struct Others {
    place: usize,
    look: usize,
    dots: Vec<Dot>,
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
fn band(plot: &mut PlotUi<'_>, dots: &[Dot], colour: Color32) {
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

fn points(plot: &mut PlotUi<'_>, dots: &[Dot], look: usize, colour: Color32) {
    let (doubted, sure): (Vec<&Dot>, Vec<&Dot>) = dots.iter().partition(|d| d.to_check);
    let (by_hand, followed): (Vec<&Dot>, Vec<&Dot>) = sure.into_iter().partition(|d| d.by_hand);
    // A point to check has the same sign as on the video, whatever the object.
    for (dots, shape, radius, is_sure) in [
        (followed, looks::marker(look, false), 3.0, true),
        (by_hand, looks::marker(look, true), 3.0, true),
        (doubted, MarkerShape::Up, 5.5, false),
    ] {
        let dots: PlotPoints<'_> = dots.iter().map(|d| [d.time, d.value]).collect();
        let points = Points::new("points", dots)
            .shape(shape)
            .radius(radius)
            .filled(is_sure)
            .color(colour);
        plot.points(points.allow_hover(false));
    }
}

fn draw(
    plot: &mut PlotUi<'_>,
    graph: &Graph,
    now: Option<Dot>,
    look: usize,
    [data, fit, current]: [Color32; 3],
) {
    band(plot, &graph.dots, data);
    if let Some(now) = now {
        let line = VLine::new("now", now.time).color(current).width(1.5);
        plot.vline(line.allow_hover(false));
    }
    if !graph.curve.is_empty() {
        let line = Line::new("best fit", graph.curve.clone());
        plot.line(line.color(fit).width(2.0).allow_hover(false));
    }
    points(plot, &graph.dots, look, data);
    if let Some(now) = now {
        let point = Points::new("now", [now.time, now.value]).radius(6.0);
        plot.points(point.filled(false).color(current).allow_hover(false));
    }
}

/// Go to the point that was clicked, or along with a drag.
fn point(
    ui: &Ui,
    session: &mut Session,
    graph: &Graph,
    others: &[Others],
    plot: &PlotResponse<()>,
) {
    let response = &plot.response;
    let to_check = match session.to_check().len() {
        0 => String::new(),
        n => format!(", {n} to check"),
    };
    let of = match session.has_several() {
        true => format!(" of {}", session.chosen_object().name),
        false => String::new(),
    };
    let name = format!(
        "Graph of {} against time, {} points{of}{to_check}",
        graph.label,
        graph.dots.len()
    );
    response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, &name));
    if !session.is_settled() {
        return;
    }
    if let Some(at) = response.interact_pointer_pos() {
        if response.clicked()
            && let Some(place) = nearest_other(graph, others, &plot.transform, at)
        {
            session.choose_object(place);
        }
        session.show_time(plot.transform.value_from_position(at).x);
    }
    if response.has_focus() {
        keep_arrows(ui, response.id);
        if let Some(by) = arrows(ui) {
            session.step_by((by.x - by.y) as isize);
        }
    }
}

/// The object whose point was clicked, if that is not the chosen one.
fn nearest_other(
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
