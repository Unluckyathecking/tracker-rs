//! The graph, and what to draw on it.

use super::dots::{Others, band, nearest_other, points};
use super::limits;
use super::lines;
use super::on_graph::is_pointing;
use super::on_show::Along;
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
use super::{looks, objects, stack};
use crate::model::{Aim, Dot, End, Graph, Kind, Limits, Session, told};
use eframe::egui::{
    Button, CentralPanel, Color32, ComboBox, FontId, Frame, Label, Margin, Panel, Rangef, Rect,
    RichText, Role, Shape, Stroke, TextStyle, Ui, UiBuilder, WidgetInfo,
    containers::menu::MenuButton, pos2, vec2,
};
use egui_plot::{
    AxisHints, GridInput, Line, Plot, PlotPoint, PlotResponse, PlotTransform, PlotUi, Points,
    VLine, uniform_grid_spacer,
};
use std::cell::{Cell, RefCell};
use std::ops::{Range, RangeInclusive};
use std::rc::Rc;
use tracker_core::geom::Measured;
use tracker_core::notation::written;

/// A graph with its axes is low below this height.
const LOW: f32 = 100.0;

/// The chosen graph. While a tool has it there is no curve, or the numbers of the tool would
/// seem to be those of the curve.
fn without_curve_if(is_taken: bool, session: &Session) -> Graph {
    let mut graph = session.graph();
    if is_taken {
        graph.curve.clear();
    }
    graph
}

/// How the values of a graph stand up its side.
fn up_the_side(graph: &Graph) -> Along {
    let largest = graph.dots.iter().map(|dot| dot.value.abs());
    Along::new(&graph.unit, largest.fold(0.0, f64::max))
}

/// The words along its two axes, with how the numbers stand there.
fn axes(graph: &Graph) -> [limits::Named; 2] {
    let axes = [("Time", Along::time()), (graph.name, up_the_side(graph))];
    axes.map(|(name, along)| (along.label(name), along))
}

/// Returns what is to be done with a picture of the graph.
pub fn show(
    ui: &mut Ui,
    session: &mut Session,
    screen: &mut Screen,
    tools: &mut Toolbox,
) -> Option<Wish> {
    let is_taken = tools.takes_graph(session);
    let graph = without_curve_if(is_taken, session);
    let shown = screen.shown();
    let now = graph.dots.iter().find(|d| Some(d.frame) == shown).copied();
    let whole = ui.available_height();
    objects::row(ui, session);
    let names = whole - ui.available_height();
    let (is_narrow, is_tight) = (objects::is_narrow(ui), objects::is_tight(ui));
    let has_times = session.project().has_times().is_ok();
    let mut wish = None;
    let chosen = session.chosen_graph();
    screen.graph_zooms[chosen].turn_to(session.graph_name());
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
                let zoom = &mut screen.graph_zooms[chosen];
                limits::button(ui, session, zoom, &axes(&graph));
            }
            readout(ui, session, &graph, now);
        }
    });
    let short = is_short(ui);
    // More graphs need more of it.
    let more = stack::MORE * (session.graphs().len() - 1) as f32;
    let room = ui.available_height() - more;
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
                let height = (room - results::GRAPH).max(0.4 * (room + more) - 0.5 * more);
                tools.readings(ui, session, height);
            }
        });
    // Another one may have been chosen in the menu just now.
    let graph = match session.graph_name() == graph.symbol {
        true => graph,
        false => without_curve_if(is_taken, session),
    };
    CentralPanel::no_frame().show(ui, |ui| {
        let graphs = session.graphs();
        if let [(kind, way)] = graphs[..] {
            let zoom = &mut screen.graph_zooms[0];
            zoom.is_beside = false;
            zoom.is_passed_over = false;
            let others = session.other_dots_of(kind, way).into_iter();
            let one = One {
                others: others.map(Others::from).collect(),
                graph,
                place: 0,
                is_chosen: true,
                is_lowest: true,
                now: now.map(|dot| dot.time),
                together: None,
            };
            if let Some(area) = one.show(ui, session, screen, tools) {
                screen.graph_area = Some(area);
            }
        } else {
            several(ui, session, screen, tools, graph);
        }
    });
    wish
}

/// The graphs that there is room for, one under the other. The `chosen` one may have lost its
/// curve to a tool.
fn several(
    ui: &mut Ui,
    session: &mut Session,
    screen: &mut Screen,
    tools: &mut Toolbox,
    chosen: Graph,
) {
    let graphs = session.graphs();
    let at = session.chosen_graph();
    let is_narrow = objects::is_narrow(ui);
    let places = stack::Places::of(ui.max_rect(), graphs.len(), at, is_narrow);
    let keys = places.with_keys(ui, at);
    let mut chosen = Some(chosen);
    let drawn = places.shown.clone().map(|place| {
        let (kind, way) = graphs[place];
        let graph = match place == at {
            true => chosen.take(),
            false => None,
        };
        let others = session.other_dots_of(kind, way).into_iter();
        One {
            graph: graph.unwrap_or_else(|| session.graph_of(kind, way)),
            others: others.map(Others::from).collect(),
            place,
            is_chosen: place == at,
            is_lowest: place + 1 == places.shown.end,
            now: None,
            together: None,
        }
    });
    let mut drawn: Vec<One> = drawn.collect();
    // The first and the last point have no velocity, but the graphs begin and end together.
    let ends = drawn.iter().flat_map(One::ends);
    let ends = ends.fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], at| {
        [low.min(at), high.max(at)]
    });
    let now = drawn.iter().find_map(|one| one.time_of(screen.shown()?));
    let width = Cell::new(0.0);
    screen.graph_area = Some(ui.max_rect());
    for (one, (_, area)) in drawn.iter_mut().zip(&places.areas) {
        one.now = now;
        one.together = Some(Together {
            ends,
            side: screen.graph_side,
            width: &width,
        });
        let zoom = &mut screen.graph_zooms[one.place];
        zoom.turn_to(one.graph.symbol);
        zoom.is_beside = !one.is_chosen;
        zoom.is_passed_over = one.place != keys;
        let axes = axes(&one.graph);
        let name = axes[1].0.clone();
        let brief = axes[1].1.label(one.graph.symbol);
        stack::line(
            ui,
            session,
            &places,
            (one.place, &name, &brief),
            |ui, session| {
                limits::button(ui, session, zoom, &axes);
            },
        );
        let builder = UiBuilder::new().id_salt(one.graph.symbol).max_rect(*area);
        let mut ui = ui.new_child(builder);
        one.show(&mut ui, session, screen, tools);
    }
    if screen.graph_side != width.get() {
        screen.graph_side = width.get();
        ui.ctx().request_repaint();
    }
}

/// What graphs under one another have in common.
#[derive(Clone, Copy)]
struct Together<'a> {
    /// The times that all of them have room for.
    ends: [f64; 2],
    /// How wide the numbers and words up the side are to be.
    side: f32,
    /// How wide the widest of them have to be.
    width: &'a Cell<f32>,
}

/// One graph to draw.
struct One<'a> {
    graph: Graph,
    others: Vec<Others>,
    /// Among all graphs, from the top.
    place: usize,
    /// The curves and the tools are about this one.
    is_chosen: bool,
    /// Whether it has the times along the bottom.
    is_lowest: bool,
    /// The time on show.
    now: Option<f64>,
    together: Option<Together<'a>>,
}

impl One<'_> {
    fn dots(&self) -> impl Iterator<Item = &Dot> {
        let others = self.others.iter().flat_map(|other| &other.dots);
        self.graph.dots.iter().chain(others)
    }

    /// When the first and the last point are.
    fn ends(&self) -> impl Iterator<Item = f64> {
        let all = [&self.graph.dots].into_iter();
        let all = all.chain(self.others.iter().map(|other| &other.dots));
        let ends = all.flat_map(|dots| [dots.first(), dots.last()]);
        ends.flatten().map(|dot| dot.time)
    }

    fn time_of(&self, frame: usize) -> Option<f64> {
        self.graph.time_of(frame)
    }

    /// Returns where it is with the numbers of its axes, if there are points enough.
    fn show(
        &self,
        ui: &mut Ui,
        session: &mut Session,
        screen: &mut Screen,
        tools: &mut Toolbox,
    ) -> Option<Rect> {
        let (graph, others) = (&self.graph, &self.others);
        // One point has no scale to draw it to.
        if graph.dots.len() < 2 && others.iter().all(|other| other.dots.len() < 2) {
            let why = session.problem().unwrap_or(session.too_few_points());
            ui.label(why);
            if self.is_chosen {
                times::button(ui, session, screen);
            }
            return None;
        }
        let area = ui.max_rect();
        let look = session.chosen_object().look;
        let is_low = ui.available_height() < LOW;
        let all: Vec<Dot> = self.dots().copied().collect();
        let lines = match self.is_chosen {
            true => tools.graph_lines(session),
            false => Vec::new(),
        };
        let room = lines::room(&all, &lines);
        let limits = session.limits_of(graph.symbol);
        let plot = plot(ui, self, look, screen.shown(), (&room, limits));
        lines::draw(ui, &plot.transform, &lines);
        // Once is enough for all graphs.
        let dots = if self.is_chosen { &all[..] } else { &[] };
        let key = to_check::key(ui, dots, &plot.transform, session.has_several());
        if let Some(key) = key {
            to_check::on_key(ui, key, session, screen);
        }
        point(ui, session, graph, others, &plot);
        let places = limits::Places::of(&all, &room);
        let zoom = &mut screen.graph_zooms[self.place];
        limits::act(ui, session, zoom, &plot, &places);
        match self.is_chosen {
            true if tools.takes_graph(session) => {
                tools.on_graph(ui, session, graph, &plot, &mut screen.graph_press);
            }
            true => stretch(ui, session, &plot.transform),
            false => {}
        }
        let frame = *plot.transform.frame();
        if self.together.is_none() && objects::is_narrow(ui) {
            limits::corner_button(ui, session, zoom, &axes(graph), frame);
        }
        limits::note(ui, session, zoom, &plot.transform, &places, key);
        // It would be cut off beside a low one, where the axis still says the unit.
        if !is_low && self.is_lowest {
            units::beside_axes(ui, session, frame);
        }
        Some(area)
    }
}

/// How wide the button that saves the graph is.
const SIGN: f32 = 28.0;

fn save(ui: &mut Ui, session: &Session) -> Option<Wish> {
    let can_save = save_graph::is_possible(session);
    let button = Button::new("").min_size(vec2(SIGN, ui.spacing().interact_size.y));
    let shown = ui.add_enabled_ui(can_save, |ui| {
        let (response, chosen) = MenuButton::from_button(button).ui(ui, |ui| {
            save_graph::choices(ui, save_graph::there_is(session))
        });
        paint_sign(ui, &response, Sign::Save);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, can_save, save_graph::SIGN));
        response.on_hover_text(save_graph::SIGN);
        chosen
    });
    shown.inner?.inner
}

/// `is_tight` is whether the buttons and the reading behind them need the room.
fn choose(ui: &mut Ui, session: &mut Session, is_tight: bool) {
    let before = (session.kind(), session.way());
    let (mut kind, mut way) = before;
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
        stack::choices(ui, session);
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
    if (kind, way) != before {
        session.show_here(kind, way);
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
    one: &One<'_>,
    look: usize,
    shown: Option<usize>,
    (room_for, limits): (&[f64], Limits),
) -> PlotResponse<()> {
    let graph = &one.graph;
    let p = palette(ui);
    let colours = looks::colours(ui);
    let words = |text: String| RichText::new(text).size(13.0).color(p.ink);
    let (along, up) = (Along::time(), up_the_side(graph));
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
    // To see how wide they are.
    let numbers = Rc::new(RefCell::new(Vec::new()));
    let drawn = numbers.clone();
    let side = one.together.map_or(0.0, |together| together.side);
    // A low graph has two numbers at least then, which it cannot be read without. They may
    // stand out a little, as there is room between the graphs.
    let (edge, apart_up) = match one.together {
        Some(_) => (5.0, 1.85),
        None => (10.0, 2.5),
    };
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
            let fits = is_clear_of_ends(mark.value, range, edge / room.y);
            if fits {
                let text = on_y.number(mark.value, mark.step_size);
                drawn.borrow_mut().push(text.clone());
                text
            } else {
                String::new()
            }
        })
        .min_thickness(side.max(14.0))
        .label_spacing(match one.together {
            Some(_) => Rangef::new(14.0, 20.0),
            None => Rangef::new(16.0, 22.0),
        });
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
            up.steps(apart_up * grid.base_step_size)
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
        .label_formatter(|_| None)
        .show_axes([one.is_lowest, true]);
    let plot = room_for.iter().fold(plot, |plot, y| plot.include_y(*y));
    let ends = one.together.map(|together| together.ends);
    let ends = ends.into_iter().flatten();
    let plot = ends.fold(plot, |plot, x| plot.include_x(x));
    let done = plot.show(ui, |plot| {
        limits::apply(plot, limits);
        for other in &one.others {
            band(plot, &other.dots, colours[other.look]);
            points(plot, &other.dots, other.look, colours[other.look]);
        }
        draw(plot, one, shown, look, [colours[look], p.fit, p.now]);
    });
    if let Some(together) = one.together {
        let width = side_width(ui, &numbers.borrow());
        together.width.set(width.max(together.width.get()));
    }
    done
}

/// How much room these numbers take up the side of a graph, with the words beside them.
fn side_width(ui: &Ui, numbers: &[String]) -> f32 {
    let font = TextStyle::Body.resolve(ui.style());
    let size = |text: &str, font: FontId| {
        let galley = ui
            .painter()
            .layout_no_wrap(text.into(), font, Color32::BLACK);
        galley.size()
    };
    let widths = numbers.iter().map(|text| size(text, font.clone()).x);
    let words = size("y", FontId::proportional(13.0)).y;
    // As the plot leaves room around both.
    widths.fold(0.0, f32::max) + 9.0 + 1.25 * words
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
    one: &One<'_>,
    shown: Option<usize>,
    look: usize,
    [data, fit, current]: [Color32; 3],
) {
    let graph = &one.graph;
    band(plot, &graph.dots, data);
    if let Some(now) = one.now {
        let line = VLine::new("now", now).color(current).width(1.5);
        plot.vline(line.allow_hover(false));
    }
    if !graph.curve.is_empty() {
        let line = Line::new("best fit", graph.curve.clone());
        plot.line(line.color(fit).width(2.0).allow_hover(false));
    }
    points(plot, &graph.dots, look, data);
    let now = graph.dots.iter().find(|dot| Some(dot.frame) == shown);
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
    let name = match session.limits_of(graph.symbol) {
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
