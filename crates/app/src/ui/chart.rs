//! The graph, and what to draw on it.

use super::results;
use super::screen::Screen;
use super::theme::palette;
use super::widgets::{Handle, arrows, handle, keep_arrows};
use crate::model::{Dot, Graph, Kind, Session, told};
use eframe::egui::{
    CentralPanel, Color32, ComboBox, Frame, Label, Margin, Panel, Pos2, RichText, Role, Shape,
    Stroke, Ui, WidgetInfo, pos2, vec2,
};
use egui_plot::{
    FilledArea, Line, MarkerShape, Plot, PlotPoint, PlotPoints, PlotResponse, PlotTransform,
    PlotUi, Points, VLine,
};
use tracker_core::geom::Measured;

pub fn show(ui: &mut Ui, session: &mut Session, screen: &Screen) {
    let graph = session.graph();
    choose(ui, session);
    let shown = screen.shown();
    let now = graph.dots.iter().find(|d| Some(d.frame) == shown).copied();
    readout(ui, &graph, now);
    let room = ui.available_height();
    Panel::bottom("results")
        .frame(Frame::new().inner_margin(Margin {
            top: 6,
            ..Margin::ZERO
        }))
        .show_separator_line(false)
        .show(ui, |ui| results::show(ui, session, 0.45 * room));
    CentralPanel::no_frame().show(ui, |ui| {
        if graph.dots.is_empty() {
            let why = session
                .problem()
                .unwrap_or("The graph starts after a few points.");
            ui.label(why);
            return;
        }
        let plot = plot(ui, &graph, now);
        point(ui, session, &graph, &plot);
        stretch(ui, session, &plot.transform);
    });
}

fn choose(ui: &mut Ui, session: &mut Session) {
    let (mut kind, mut way) = (session.kind(), session.way());
    ui.horizontal(|ui| {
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
        ui.label(RichText::new("against time").color(palette(ui).weak));
    });
    if (kind, way) != (session.kind(), session.way()) {
        session.draw(kind, way);
    }
}

/// The numbers at the frame on show.
fn readout(ui: &mut Ui, graph: &Graph, now: Option<Dot>) {
    let text = match now {
        Some(Dot {
            time, value, sigma, ..
        }) => format!(
            "t = {time:.3} s   {} = {}",
            graph.symbol,
            told(Measured { value, sigma }, &graph.unit)
        ),
        None => "No point in this frame".into(),
    };
    let text = RichText::new(text).monospace().color(palette(ui).ink);
    ui.add(Label::new(text).truncate());
}

fn plot(ui: &mut Ui, graph: &Graph, now: Option<Dot>) -> PlotResponse<()> {
    let p = palette(ui);
    let axis = |text: &str| RichText::new(text.to_owned()).size(13.0).color(p.ink);
    Plot::new("graph")
        .x_axis_label(axis("Time (s)"))
        .y_axis_label(axis(&graph.label))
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
    plot.add(
        FilledArea::new("95 % interval", &times, &low, &high)
            .fill_color(data.gamma_multiply(0.22))
            .allow_hover(false),
    );
    if let Some(now) = now {
        let line = VLine::new("now", now.time).color(current).width(1.5);
        plot.vline(line.allow_hover(false));
    }
    for (by_hand, shape) in [(false, MarkerShape::Circle), (true, MarkerShape::Square)] {
        let dots = graph.dots.iter().filter(|d| d.by_hand == by_hand);
        let dots: PlotPoints<'_> = dots.map(|d| [d.time, d.value]).collect();
        let points = Points::new("points", dots)
            .shape(shape)
            .radius(2.6)
            .color(data);
        plot.points(points.allow_hover(false));
    }
    if !graph.curve.is_empty() {
        let line = Line::new("best fit", graph.curve.clone());
        plot.line(line.color(fit).width(2.0).allow_hover(false));
    }
    if let Some(now) = now {
        let point = Points::new("now", [now.time, now.value]).radius(6.0);
        plot.points(point.filled(false).color(current).allow_hover(false));
    }
}

/// Go to the point that was clicked, or along with a drag.
fn point(ui: &Ui, session: &mut Session, graph: &Graph, plot: &PlotResponse<()>) {
    let response = &plot.response;
    let name = format!(
        "Graph of {} against time, {} points",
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
    let nudge = x(session.clip.time(1) * session.project().time_scale()) - x(0.0);
    let colour = palette(ui).fit;
    for (name, t) in [
        ("Start of the fitted part", from),
        ("End of the fitted part", to),
    ] {
        let at = pos2(x(t), frame.bottom());
        let line = [pos2(at.x, frame.top()), at];
        let stroke = Stroke::new(1.0, colour);
        ui.painter()
            .extend(Shape::dashed_line(&line, stroke, 4.0, 4.0));
        let handle = handle(ui, at, name, nudge.max(1.0));
        handle.paint(ui, at, colour);
        if let Some(by) = handle.moved {
            let time = transform
                .value_from_position(Pos2::new(at.x + by.x, at.y))
                .x;
            let ends = if t == from { (time, to) } else { (from, time) };
            session.set_stretch(Some(ends));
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
