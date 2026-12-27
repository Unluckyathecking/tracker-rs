//! The graph, and what to draw on it.

use super::along::Along;
use super::dots::{Others, band, nearest_other, points};
use super::limits;
use super::lines;
use super::on_graph::is_pointing;
use super::results;
use super::save_graph::{self, Wish};
use super::screen::Screen;
use super::signs::Sign;
use super::theme::{is_short, palette};
use super::times;
use super::to_check;
use super::toolbox::Toolbox;
use super::units;
use super::widgets::{Handle, arrows, fits, handle, keep_arrows, paint_sign, within};
use super::{looks, objects};
use crate::model::{Aim, Dot, End, Graph, Kind, Limits, Session, told};
use eframe::egui::{
    Button, CentralPanel, Color32, ComboBox, FontId, Frame, Label, Margin, Panel, Rangef, RichText,
    Role, Shape, Stroke, Ui, WidgetInfo, containers::menu::MenuButton, pos2, vec2,
};
use egui_plot::{
    AxisHints, GridInput, Line, Plot, PlotPoint, PlotResponse, PlotTransform, PlotUi, Points,
    VLine, uniform_grid_spacer,
};
use std::ops::{Range, RangeInclusive};
use tracker_core::geom::Measured;
use tracker_core::notation::written;

/// A graph with its axes is low below this height.
const LOW: f32 = 100.0;

/// Returns what is to be done with a picture of the graph.
pub fn show(
    ui: &mut Ui,
    session: &mut Session,
    screen: &mut Screen,
    tools: &mut Toolbox,
) -> Option<Wish> {
    let is_taken = tools.takes_graph(session);
    let graph = match is_taken {
        // Or the numbers of the tool would seem to be those of the curve.
        true => Graph {
            curve: Vec::new(),
            ..session.graph()
        },
        false => session.graph(),
    };
    let shown = screen.shown();
    let now = graph.dots.iter().find(|d| Some(d.frame) == shown).copied();
    let whole = ui.available_height();
    objects::row(ui, session);
    let names = whole - ui.available_height();
    let (is_narrow, is_tight) = (objects::is_narrow(ui), objects::is_tight(ui));
    let has_times = session.project().has_times().is_ok();
    let mut wish = None;
    screen.graph_zoom.turn_to(session.graph_name());
    let largest = graph.dots.iter().map(|dot| dot.value.abs());
    let up = Along::new(&graph.unit, largest.fold(0.0, f64::max));
    let axes = [("Time", Along::time()), (graph.name, up)];
    let axes = axes.map(|(name, along)| (along.label(name), along));
    // Wrapped, as a reading that sticks out would push the graph out of the window too.
    ui.horizontal_wrapped(|ui| {
        if is_narrow {
            // Or a value with its ± does not fit behind the sign.
            ui.spacing_mut().item_spacing.x = 4.0;
        }
        choose(ui, session, is_tight);
        if !is_narrow {
            objects::add_to_one(ui, session, true);
        } else if is_tight {
            objects::add_to_one(ui, session, false);
        }
        wish = save(ui, session);
        if has_times {
            if !is_narrow {
                limits::button(ui, session, &mut screen.graph_zoom, &axes);
            }
            readout(ui, session, &graph, now);
        }
    });
    let short = is_short(ui);
    let room = ui.available_height();
    Panel::bottom("results")
        .frame(Frame::new().inner_margin(Margin {
            top: if short { 2 } else { 6 },
            ..Margin::ZERO
        }))
        .show_separator_line(false)
        .show(ui, |ui| {
            if !has_times {
                // Every one of them would need a time.
            } else if !is_taken {
                results::show(ui, session, screen, room, names);
            } else if !short {
                let height = (room - results::GRAPH).max(0.4 * room);
                tools.readings(ui, session, height);
            }
        });
    CentralPanel::no_frame().show(ui, |ui| {
        let others = session.other_dots();
        let others: Vec<Others> = others.into_iter().map(Others::from).collect();
        // One point has no scale to draw it to.
        if graph.dots.len() < 2 && others.iter().all(|other| other.dots.len() < 2) {
            let why = session.problem().unwrap_or(session.too_few_points());
            ui.label(why);
            times::button(ui, session, screen);
            return;
        }
        screen.graph_area = Some(ui.max_rect());
        let look = session.chosen_object().look;
        let is_low = ui.available_height() < LOW;
        let all = others.iter().flat_map(|other| &other.dots);
        let all: Vec<Dot> = graph.dots.iter().chain(all).copied().collect();
        let lines = tools.graph_lines(session);
        let room = lines::room(&all, &lines);
        let limits = session.limits();
        let plot = plot(ui, &graph, &others, look, now, (&room, limits));
        lines::draw(ui, &plot.transform, &lines);
        let key = to_check::key(ui, &all, &plot.transform, session.has_several());
        if let Some(key) = key {
            to_check::on_key(ui, key, session, screen);
        }
        point(ui, session, &graph, &others, &plot);
        let places = limits::Places::of(&all, &room);
        limits::act(ui, session, &mut screen.graph_zoom, &plot, &places);
        if is_taken {
            tools.on_graph(ui, session, &graph, &plot, &mut screen.graph_press);
        } else {
            stretch(ui, session, &plot.transform);
        }
        if is_narrow {
            let frame = *plot.transform.frame();
            limits::corner_button(ui, session, &mut screen.graph_zoom, &axes, frame);
        }
        limits::note(
            ui,
            session,
            &mut screen.graph_zoom,
            &plot.transform,
            &places,
            key,
        );
        // It would be cut off beside a low one, where the axis still says the unit.
        if !is_low {
            units::beside_axes(ui, session, *plot.transform.frame());
        }
    });
    wish
}

/// How wide the button that saves the graph is.
const SIGN: f32 = 28.0;

fn save(ui: &mut Ui, session: &Session) -> Option<Wish> {
    let can_save = save_graph::is_possible(session);
    let button = Button::new("").min_size(vec2(SIGN, ui.spacing().interact_size.y));
    let shown = ui.add_enabled_ui(can_save, |ui| {
        let (response, chosen) = MenuButton::from_button(button).ui(ui, save_graph::choices);
        paint_sign(ui, &response, Sign::Save);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, can_save, save_graph::SIGN));
        response.on_hover_text(save_graph::SIGN);
        chosen
    });
    shown.inner?.inner
}

/// `is_tight` is whether the buttons and the reading behind them need the room.
fn choose(ui: &mut Ui, session: &mut Session, is_tight: bool) {
    let (mut kind, mut way) = (session.kind(), session.way());
    let chosen = if is_tight {
        kind.short_name()
    } else {
        kind.name()
    };
    let combo = ComboBox::from_id_salt("quantity").selected_text(chosen);
    let combo = combo.show_ui(ui, |ui| {
        for k in Kind::ALL {
            ui.selectable_value(&mut kind, k, k.name());
        }
    });
    combo.response.accessible_name("What to draw");
    let chosen = if is_tight {
        way.short_name()
    } else {
        way.name()
    };
    let combo = ComboBox::from_id_salt("direction").selected_text(chosen);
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
        None if !session.uses(session.frame()) => {
            ["This frame is not used", "Not used", "Not used"].map(String::from)
        }
        None => ["No point in this frame", "No point here", "No point"].map(String::from),
    };
    let font = FontId::proportional(13.0);
    let room = ui.available_size_before_wrap().x;
    let fitting = all.iter().find(|text| fits(ui, text, font.clone(), room));
    if fitting.is_none() && is_short(ui) {
        // The graph needs the height of another line more.
        return;
    }
    let text = fitting.unwrap_or(&all[2]);
    let text = RichText::new(text).font(font).color(palette(ui).ink);
    // On a line of its own rather than broken in two.
    ui.add(Label::new(text).extend());
}

fn plot(
    ui: &mut Ui,
    graph: &Graph,
    others: &[Others],
    look: usize,
    now: Option<Dot>,
    (room_for, limits): (&[f64], Limits),
) -> PlotResponse<()> {
    let p = palette(ui);
    let colours = looks::colours(ui);
    let words = |text: String| RichText::new(text).size(13.0).color(p.ink);
    let largest = graph.dots.iter().map(|dot| dot.value.abs());
    let up = Along::new(&graph.unit, largest.fold(0.0, f64::max));
    let along = Along::time();
    // The full words need this much height, turned on their side.
    let across = if ui.available_height() > 190.0 {
        up.label(graph.name)
    } else {
        up.label(graph.symbol)
    };
    let room = ui.available_size();
    // So low that a line for the words would take half of it, the numbers have the unit.
    let is_low = room.y < LOW;
    let (on_x, on_y) = (along.clone(), up.clone());
    let time = AxisHints::new_x()
        .label(words(match is_low {
            true => String::new(),
            false => along.label("Time"),
        }))
        .formatter(move |mark, range| {
            let mut text = on_x.number(mark.value, mark.step_size);
            if is_low {
                text.push('\u{a0}');
                text.push_str(&on_x.unit());
            }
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
                on_y.number(mark.value, mark.step_size)
            } else {
                String::new()
            }
        })
        .label_spacing(Rangef::new(16.0, 22.0));
    let plot = Plot::new("graph")
        .custom_x_axes(vec![time])
        .custom_y_axes(vec![value])
        .x_grid_spacer(uniform_grid_spacer(move |grid| {
            // With their unit the numbers are longer.
            let apart = if is_low { 7.0 } else { 4.5 };
            let seen = along.seen(grid);
            wide_steps(apart * seen.base_step_size, &seen).map(|step| along.back(step))
        }))
        .y_grid_spacer(uniform_grid_spacer(move |grid| {
            up.steps(2.5 * grid.base_step_size)
        }))
        .grid_color(p.line)
        .grid_fade(0.6)
        .allow_zoom(false)
        .allow_drag(false)
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .allow_double_click_reset(false)
        .allow_axis_zoom_drag(false)
        .show_crosshair(false)
        // Its own least height would push the times out of sight behind the buttons.
        .min_size(vec2(64.0, 20.0))
        .set_margin_fraction(vec2(0.04, 0.09))
        .label_formatter(|_| None);
    let plot = room_for.iter().fold(plot, |plot, y| plot.include_y(*y));
    plot.show(ui, |plot| {
        limits::apply(plot, limits);
        for other in others {
            band(plot, &other.dots, colours[other.look]);
            points(plot, &other.dots, other.look, colours[other.look]);
        }
        draw(plot, graph, now, look, [colours[look], p.fit, p.now]);
    })
}

/// Round steps between the lines, at least this far apart, so that each has room
/// for its number.
pub fn steps(least: f64) -> [f64; 3] {
    let least = least.max(1e-12);
    let ten = 10f64.powf(least.log10().floor());
    let round = [1.0, 2.0, 5.0, 10.0].map(|by| by * ten);
    let step = round.into_iter().find(|step| *step >= least);
    let step = step.unwrap_or(10.0 * ten);
    [step, 10.0 * step, 100.0 * step]
}

/// The same, further apart where long numbers need it, as they do from close by.
fn wide_steps(least: f64, grid: &GridInput) -> [f64; 3] {
    let wider = |[step, ..]: &[f64; 3]| {
        let (low, high) = grid.bounds;
        let ends = [low, high].map(|end| number((end / step).round() * step, *step));
        let longest = ends.iter().map(|text| text.chars().count()).max();
        // Four of them fit as it is. Each line of the grid is eight points from the last.
        let more = longest.unwrap_or(0).saturating_sub(4) as f64;
        least + more * 7.4 / 8.0 * grid.base_step_size
    };
    let first = steps(least);
    steps(wider(&first))
}

/// A number for a line, with as many decimals as the step between lines needs.
pub fn number(value: f64, step: f64) -> String {
    let digits = (-step.log10().floor()).clamp(0.0, 12.0) as usize;
    let text = format!("{value:.digits$}");
    let text = match text.split_once('.') {
        Some(_) => text.trim_end_matches('0').trim_end_matches('.'),
        None => &text,
    };
    if text == "-0" {
        "0".into()
    } else {
        written(text).replace('-', "−")
    }
}

/// Whether a number that takes up this part of the axis on each side of its line
/// can be drawn whole.
pub fn is_clear_of_ends(value: f64, range: &RangeInclusive<f64>, part: f32) -> bool {
    let margin = f64::from(part) * (range.end() - range.start());
    (range.start() + margin..=range.end() - margin).contains(&value)
}

/// Where points follow each other closely enough to draw something between them.
/// Nobody knows how the object moved in a gap.
pub fn unbroken(times: &[f64]) -> Vec<Range<usize>> {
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
    let name = match session.limits() {
        limits if limits.is_none() => name,
        limits => {
            let dots = graph.dots.iter();
            let seen = dots.filter(|dot| limits.hold([dot.time, dot.value]));
            format!("{name}, {} in view", seen.count())
        }
    };
    response.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, &name));
    let is_pointing = is_pointing(ui);
    if !session.is_settled() {
        return;
    }
    if let Some(at) = response.interact_pointer_pos().filter(|_| is_pointing) {
        if response.clicked()
            && session.aim() == Aim::Nothing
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
        let Some(at) = within(ui, name, at, frame) else {
            continue;
        };
        let line = [pos2(at.x, frame.top()), pos2(at.x, frame.bottom())];
        let stroke = Stroke::new(1.0, colour);
        ui.painter()
            .extend(Shape::dashed_line(&line, stroke, 4.0, 4.0));
        let handle = handle(ui, at, name, 1.0);
        handle.paint(ui, at, colour);
        if let Some(by) = handle.moved {
            if handle.by_pointer {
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
