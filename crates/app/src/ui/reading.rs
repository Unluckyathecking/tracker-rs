//! Choosing a part of the graph, and the numbers that it gives.

use super::remarks::{Headline, say};
use super::results::unbroken;
use super::theme::{is_short, palette};
use super::widgets::{fits, handle};
use crate::model::{End, Graph, Kind, Part, PartReading, Remark, Session, Step, Way};
use crate::tools::GRADIENT;
use eframe::egui::{Button, FontId, Pos2, Rect, Response, RichText, ScrollArea, Ui, pos2};
use egui_plot::{PlotPoint, PlotResponse, PlotTransform};

/// What the numbers were worked out from: the state of the project, the object, the graph
/// and the part.
type Source = (u64, u32, Kind, Way, Part);

#[derive(Default)]
pub struct Reader {
    /// The part chosen, or else the whole graph.
    part: Option<Part>,
    /// Where the button went down for the drag that is going on.
    from: Option<Pos2>,
    /// The last numbers, so as not to work them out for every picture of a clip that plays.
    known: Option<(Source, Result<PartReading, String>)>,
}

impl Reader {
    fn part(&self, graph: &Graph) -> Option<Part> {
        let chosen = self.part.and_then(|part| part.on(graph));
        chosen.or_else(|| Part::whole(graph))
    }

    fn read(&mut self, session: &Session, part: Part) -> Result<PartReading, String> {
        let object = session.chosen_object().number;
        let (kind, way) = (session.kind(), session.way());
        let source = (session.revision(), object, kind, way, part);
        let known = self.known.take().filter(|(from, _)| *from == source);
        let (_, found) = self
            .known
            .insert(known.unwrap_or_else(|| (source, session.read(part))));
        found.clone()
    }
}

/// Whether the tool for it is in use at the graph.
pub fn is_on(session: &Session) -> bool {
    session.in_hand() == Some(GRADIENT) && session.step() == Step::Graph
}

/// The numbers, in the place of those of the curve. They take at most this height.
pub fn show(ui: &mut Ui, session: &Session, reader: &mut Reader, height: f32) {
    // A deeper one would dim the last line that shows in a short window.
    ui.spacing_mut().scroll.fade.size = 6.0;
    ScrollArea::vertical()
        .id_salt("reading")
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let Some(part) = reader.part(&session.graph()) else {
                ui.label("There are no points to read.");
                return;
            };
            match reader.read(session, part) {
                Ok(read) => numbers(ui, session, reader, &read),
                Err(why) => {
                    ui.label(why);
                    whole(ui, reader);
                }
            }
        });
}

/// Goes back to the whole graph, if only a part of it is being read.
fn whole(ui: &mut Ui, reader: &mut Reader) {
    let button = Button::new(RichText::new("Whole graph").small());
    if reader.part.is_some() && ui.add(button).clicked() {
        reader.part = None;
    }
}

fn numbers(ui: &mut Ui, session: &Session, reader: &mut Reader, read: &PartReading) {
    ui.horizontal_wrapped(|ui| {
        say(ui, &read.stretch, false);
        whole(ui, reader);
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        let font = FontId::proportional(15.0);
        let start = ui.cursor().left();
        for number in &read.numbers {
            let number = match number.contains(" = ") {
                true => unbroken(number),
                false => number.clone(),
            };
            // A number must not be read without its uncertainty.
            let left = ui.available_size_before_wrap().x;
            if ui.cursor().left() > start && !fits(ui, &number, font.clone(), left) {
                ui.end_row();
            }
            ui.label(RichText::new(number).font(font.clone()));
        }
    });
    let headline = Headline::new(ui, &read.remarks, !is_short(ui));
    if let Some(headline) = &headline {
        headline.show(ui);
    }
    let analysis = session.analysis();
    if !analysis.not_covered.is_empty() {
        say(ui, &analysis.not_covered, false);
    }
    for about in &read.about {
        say(ui, about, false);
    }
    let is_told = |remark: &Remark| {
        headline
            .as_ref()
            .is_some_and(|headline| headline.tells(remark))
    };
    for remark in read.remarks.iter().filter(|remark| !is_told(remark)) {
        say(ui, &remark.text, remark.is_warning);
    }
    let covered = format!(" {}", analysis.not_covered);
    let about = analysis
        .about_uncertainties()
        .replace(covered.trim_end(), "");
    say(ui, &about, false);
}

/// Take the part from a drag along the graph, and draw it with a handle at each end. The
/// drag goes on moving through the clip as well.
pub fn choose(ui: &Ui, reader: &mut Reader, graph: &Graph, plot: &PlotResponse<()>) {
    let transform = &plot.transform;
    let frame_at = |at: Pos2| graph.nearest(transform.value_from_position(at).x);
    if let Some((from, to)) = dragged(ui, reader, &plot.response)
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
            Some(_) if handle.by_pointer => {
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
fn dragged(ui: &Ui, reader: &mut Reader, graph: &Response) -> Option<(Pos2, Pos2)> {
    const SLIP: f32 = 6.0;
    if graph.is_pointer_button_down_on() {
        // It is no longer known once the button is let go.
        reader.from = ui.input(|i| i.pointer.press_origin());
    }
    // On a slow computer the last movement comes together with the release.
    let is_dragged = graph.dragged() || graph.drag_stopped();
    let ends = reader.from.zip(graph.interact_pointer_pos());
    ends.filter(|(from, to)| is_dragged && from.distance(*to) > SLIP)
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
