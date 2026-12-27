//! Reading a part of the graph: its gradient, the area under it and its average.

mod model;

use super::{GraphCanvas, Plugin};
use crate::model::{End, Graph, Kind, Remark, Session, Step, Way};
use crate::ui::theme::is_short;
use crate::ui::{Headline, fits, say, unbroken};
use eframe::egui::{Button, FontId, Rect, RichText, Ui};
use model::{Part, PartReading};
use tracker_core::export::Part as PartOfPicture;

/// What the numbers were worked out from: the state of the project, the object, the graph
/// and the part.
type Source = (u64, u32, Kind, Way, Part);

#[derive(Default)]
pub struct Gradient {
    /// The part chosen, or else the whole graph.
    part: Option<Part>,
    /// The last numbers, so as not to work them out for every picture of a clip that plays.
    known: Option<(Source, Result<PartReading, String>)>,
}

impl Gradient {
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

    /// Goes back to the whole graph, if only a part of it is being read.
    fn whole(&mut self, ui: &mut Ui) {
        let button = Button::new(RichText::new("Whole graph").small());
        if self.part.is_some() && ui.add(button).clicked() {
            self.part = None;
        }
    }

    fn numbers(&mut self, ui: &mut Ui, session: &Session, read: &PartReading) {
        ui.horizontal_wrapped(|ui| {
            say(ui, &read.stretch, false);
            self.whole(ui);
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
}

fn shade(canvas: &GraphCanvas<'_>, part: Part) {
    let ends = [part.first, part.last].map(|frame| canvas.graph.time_of(frame));
    if let [Some(from), Some(to)] = ends.map(|time| Some(canvas.to_screen(time?, 0.0).x)) {
        let painter = canvas.painter();
        let area = Rect::from_x_y_ranges(from..=to, painter.clip_rect().y_range());
        painter.rect_filled(area, 0.0, canvas.colour().gamma_multiply(0.14));
    }
}

impl Plugin for Gradient {
    fn key(&self) -> &'static str {
        "gradient"
    }

    fn name(&self) -> &'static str {
        "Gradient and area"
    }

    fn about(&self) -> &'static str {
        "Read the gradient of a part of the graph, and the area under it."
    }

    fn search(&self) -> &'static str {
        "slope integral displacement change velocity acceleration between two times"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        (session.step() != Step::Graph).then(|| "Go to the graph first.".into())
    }

    fn hint(&self, _session: &Session) -> String {
        "Drag across the graph to choose a part, or move an end of it.".into()
    }

    fn takes_graph(&self) -> bool {
        true
    }

    fn drag_graph(&mut self, _session: &mut Session, from: usize, to: usize) {
        self.part = Some(Part::between(from, to));
    }

    fn paint_graph(&mut self, canvas: &GraphCanvas<'_>, _session: &mut Session) {
        let Some(part) = self.part(canvas.graph) else {
            return;
        };
        shade(canvas, part);
        for (end, name, frame) in [
            (End::First, "Start of the part to read", part.first),
            (End::Second, "End of the part to read", part.last),
        ] {
            let hint = "Drag to read another part of the graph.";
            if let Some(to) = canvas.handle(name, hint, frame) {
                self.part = Some(part.moved(end, to));
            }
        }
    }

    fn part_of_picture(&mut self, session: &Session) -> Option<PartOfPicture> {
        let part = self.part(&session.graph())?;
        let read = self.read(session, part).ok()?;
        let readings = [read.stretch].into_iter().chain(read.numbers);
        session.part_of_picture([part.first, part.last], readings, &read.remarks)
    }

    fn readings(&mut self, ui: &mut Ui, session: &mut Session) {
        let Some(part) = self.part(&session.graph()) else {
            ui.label("There are no points to read.");
            return;
        };
        match self.read(session, part) {
            Ok(read) => self.numbers(ui, session, &read),
            Err(why) => {
                ui.label(why);
                self.whole(ui);
            }
        }
    }
}
