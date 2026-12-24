//! Choosing a part of the graph, and the numbers that it gives.

use super::results::unbroken;
use super::theme::palette;
use super::widgets::handle;
use crate::model::{End, Graph, Kind, Part, PartReading, Session, Way};
use eframe::egui::{Button, Pos2, Rect, RichText, ScrollArea, Ui, pos2};
use egui_plot::{PlotPoint, PlotResponse, PlotTransform};

/// What the numbers were worked out from.
type Source = (u64, Kind, Way, Part);

#[derive(Default)]
pub struct Reader {
    is_on: bool,
    /// The part chosen, or else the whole graph.
    part: Option<Part>,
    /// The last numbers, so as not to work them out for every picture of a clip that plays.
    known: Option<(Source, Result<PartReading, String>)>,
}

impl Reader {
    pub fn is_on(&self) -> bool {
        self.is_on
    }

    fn part(&self, graph: &Graph) -> Option<Part> {
        let chosen = self.part.and_then(|part| part.on(graph));
        chosen.or_else(|| Part::whole(graph))
    }

    fn read(&mut self, session: &Session, part: Part) -> &Result<PartReading, String> {
        let source = (session.revision(), session.kind(), session.way(), part);
        if self.known.as_ref().is_none_or(|(from, _)| *from != source) {
            self.known = None;
        }
        let (_, found) = self
            .known
            .get_or_insert_with(|| (source, session.read(part)));
        found
    }
}

/// Starts the reading.
pub fn button(ui: &mut Ui, session: &Session, reader: &mut Reader) {
    let can = session.is_settled() && session.problem().is_none();
    let button = Button::new(RichText::new("Read a part").small());
    let button = ui
        .add_enabled(can, button)
        .on_hover_text("The gradient, area and average of a part of the graph.");
    if button.clicked() {
        reader.is_on = true;
    }
}

/// The numbers, in the place of those of the curve.
pub fn show(ui: &mut Ui, session: &Session, reader: &mut Reader, graph: &Graph, room: f32) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Drag across the graph to choose a part.");
        let small = |text: &str| Button::new(RichText::new(text).small());
        if ui.add(small("Whole graph")).clicked() {
            reader.part = None;
        }
        if ui.add(small("Stop reading")).clicked() {
            reader.is_on = false;
        }
    });
    if !session.is_settled() {
        ui.label("Wait until tracking has finished, or stop it first.");
        return;
    }
    let Some(part) = reader.part(graph) else {
        ui.label("There are no points to read.");
        return;
    };
    // As for the numbers of a curve, so that the graph keeps the rest.
    let height = (0.45 * room - 34.0).max(30.0);
    ScrollArea::vertical()
        .id_salt("reading")
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| match reader.read(session, part) {
            Ok(read) => numbers(ui, read),
            Err(why) => {
                ui.label(why);
            }
        });
}

fn numbers(ui: &mut Ui, read: &PartReading) {
    let small = |text: &str| RichText::new(text).small().weak();
    ui.label(small(&read.stretch));
    for number in &read.numbers {
        ui.horizontal_wrapped(|ui| {
            let told = format!("{} = {}", number.name, unbroken(&number.value));
            ui.label(RichText::new(told).size(14.0));
            ui.label(small(&number.about));
        });
    }
    for note in &read.notes {
        ui.label(small(note));
    }
}

/// Take the part from a drag along the graph, and draw it with a handle at each end. The
/// drag goes on moving through the clip as well.
pub fn choose(
    ui: &Ui,
    session: &Session,
    reader: &mut Reader,
    graph: &Graph,
    plot: &PlotResponse<()>,
) {
    if !session.is_settled() {
        return;
    }
    let transform = &plot.transform;
    let frame_at = |at: Pos2| graph.nearest(transform.value_from_position(at).x);
    if plot.response.is_pointer_button_down_on()
        && let Some((from, to)) = dragged(ui)
        && let (Some(from), Some(to)) = (frame_at(from), frame_at(to))
        && from != to
    {
        reader.part = Some(Part::between(from, to));
    }
    let Some(part) = reader.part(graph) else {
        return;
    };
    let ends = [
        (End::First, "Start of the part to read", part.first),
        (End::Second, "End of the part to read", part.last),
    ];
    shade(ui, graph, transform, part);
    for (end, name, frame) in ends {
        let Some(x) = across(graph, transform, frame) else {
            continue;
        };
        // At the top, clear of the numbers on the axis.
        let at = pos2(x, transform.frame().top() + 10.0);
        let handle = handle(ui, at, name, 1.0);
        handle.paint(ui, at, palette(ui).now);
        let to = match handle.moved {
            // The handle itself only goes from point to point, so a small movement from
            // there would be lost.
            Some(_) if handle.response.dragged() => {
                handle.response.interact_pointer_pos().and_then(frame_at)
            }
            Some(by) => graph.along(frame, (by.x - by.y) as isize),
            None => None,
        };
        if let Some(to) = to {
            reader.part = Some(part.moved(end, to));
        }
        handle
            .response
            .on_hover_text("Drag to read another part of the graph.");
    }
}

/// From where to where the pointer has been dragged, unless it was only a click.
fn dragged(ui: &Ui) -> Option<(Pos2, Pos2)> {
    const SLIP: f32 = 6.0;
    let (from, to) = ui.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos()));
    from.zip(to).filter(|(from, to)| from.distance(*to) > SLIP)
}

fn across(graph: &Graph, transform: &PlotTransform, frame: usize) -> Option<f32> {
    let time = graph.time_of(frame)?;
    let at = transform.position_from_point(&PlotPoint::new(time, 0.0));
    Some(at.x)
}

fn shade(ui: &Ui, graph: &Graph, transform: &PlotTransform, part: Part) {
    let ends = [part.first, part.last].map(|frame| across(graph, transform, frame));
    if let [Some(from), Some(to)] = ends {
        let area = Rect::from_x_y_ranges(from..=to, transform.frame().y_range());
        let colour = palette(ui).now.gamma_multiply(0.14);
        ui.painter().rect_filled(area, 0.0, colour);
    }
}
