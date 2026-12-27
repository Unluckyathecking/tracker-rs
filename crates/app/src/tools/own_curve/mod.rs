//! Your own curve: an equation that somebody types, fitted to the points on the graph.

mod model;
mod panel;
mod words;
mod work;

use super::{GraphCanvas, GraphLine, Plugin};
use crate::model::{Answer, Graph, Session};
use eframe::egui::{Rect, Ui};
use model::Part;
use panel::{Draft, place};
use std::cell::RefCell;
use std::sync::Arc;
use tracker_core::analysis::Quantity;
use tracker_core::export::Part as PartOfPicture;
use work::{Answered, Question};

const NAME: &str = "Your own curve";

/// On the graph, where the best-fit curve has another colour and no name.
const LINE: &str = "Your curve";

/// How many answers to keep, so that looking at another graph or undoing needs no wait.
const KEPT: usize = 12;

/// The object and the graph that something is for.
type Place = (u32, Quantity);

/// The state of the project, the graph and the part that a question came from.
type Source = (u64, Place, Option<Part>);

/// What stands in the way of a question.
#[derive(Clone, Debug)]
enum Trouble {
    Stale,
    Wrong(String),
}

/// A question, or why there is none.
type Posed = Result<Arc<Question>, Trouble>;

/// What there is to show of a curve.
enum Asked {
    Done(Arc<Answered>),
    Working,
    Stale,
    Wrong(String),
}

#[derive(Default)]
pub struct OwnCurve {
    /// Kept, as the window is drawn many times a second.
    question: RefCell<Option<(Source, Posed)>>,
    /// The one that is being worked on.
    asked: Option<Arc<Question>>,
    /// The newest last.
    answers: Vec<Arc<Answered>>,
    equation: Option<Draft>,
    /// Its name, and what stands in its box.
    number: Option<(String, Draft)>,
    /// A part that is not in the project, or not yet. Nothing in it for the whole graph.
    part: Option<(Place, Option<Part>)>,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl OwnCurve {
    /// What to find for the graph on show. Nothing without an equation.
    fn question(&self, session: &Session) -> Option<Posed> {
        let typed = model::typed(session)?;
        let part = self.part(session, &session.graph());
        let source = (session.revision(), place(session), part);
        let mut kept = self.question.borrow_mut();
        if kept.as_ref().is_none_or(|(from, _)| *from != source) {
            let of = || {
                if typed.is_stale(session) {
                    return Err(Trouble::Stale);
                }
                let curve = model::parse(&typed.equation);
                let curve = curve.map_err(|wrong| Trouble::Wrong(wrong.why))?;
                let question = Question::of(session, &typed, &curve, part);
                question.map(Arc::new).map_err(Trouble::Wrong)
            };
            *kept = Some((source, of()));
        }
        kept.as_ref().map(|(_, question)| question.clone())
    }

    fn answer(&self, question: &Question) -> Option<&Arc<Answered>> {
        let mut answers = self.answers.iter().rev();
        answers.find(|answered| *answered.question == *question)
    }

    /// The answer for the graph on show. If there is none yet, somebody begins to look.
    fn ask(&mut self, session: &mut Session) -> Asked {
        let question = match self.question(session) {
            Some(Ok(question)) => question,
            Some(Err(Trouble::Stale)) => return Asked::Stale,
            Some(Err(Trouble::Wrong(why))) => return Asked::Wrong(why),
            None => return Asked::Working,
        };
        if let Some(answered) = self.answer(&question) {
            return Asked::Done(answered.clone());
        }
        let is_asked = self
            .asked
            .as_ref()
            .is_some_and(|asked| **asked == *question);
        if !(is_asked && session.is_working(model::KEY)) {
            session.start_work(question.work(model::KEY));
            self.asked = Some(question);
        }
        Asked::Working
    }

    fn keep(&mut self, answered: Arc<Answered>) {
        self.answers.push(answered);
        let old = self.answers.len().saturating_sub(KEPT);
        self.answers.drain(..old);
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

/// With an end in another frame, but never past the other end.
fn moved(part: Part, is_first: bool, frame: usize) -> Part {
    match is_first {
        true => Part {
            first: frame.min(part.last),
            ..part
        },
        false => Part {
            last: frame.max(part.first),
            ..part
        },
    }
}

/// Nothing for all of the graph, so that points that come later are in it too.
fn unless_whole(part: Part, graph: &Graph) -> Option<Part> {
    Some(part).filter(|part| Some(*part) != Part::whole(graph))
}

impl Plugin for OwnCurve {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        NAME
    }

    fn about(&self) -> &'static str {
        "Type an equation, and fit it to the points on the graph."
    }

    fn search(&self) -> &'static str {
        "custom fit formula function regression model exponential decay sine wave power law \
         constant parameter user defined"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        model::why_not(session)
    }

    fn leave(&mut self, session: &mut Session) {
        // Escape and a click elsewhere come here before the box says that it is left.
        self.keep_part(session);
        // An equation that was refused stays in its box, for when somebody comes back to it.
        self.take(session);
        self.part = None;
        self.problem = None;
        // For the line that stays.
        if model::why_not(session).is_none() && model::typed(session).is_some() {
            self.ask(session);
        }
    }

    fn hint(&self, session: &Session) -> String {
        match model::typed(session) {
            Some(_) => "Drag across the graph to fit only some of the points.".into(),
            None => "Type an equation for the points on the graph.".into(),
        }
    }

    fn takes_graph(&self) -> bool {
        true
    }

    fn drag_graph(&mut self, session: &mut Session, from: usize, to: usize) {
        let part = unless_whole(Part::between(from, to), &session.graph());
        self.part = Some((place(session), part));
    }

    fn paint_graph(&mut self, canvas: &GraphCanvas<'_>, session: &mut Session) {
        let chosen = self.part(session, canvas.graph);
        let Some(part) = chosen.or_else(|| Part::whole(canvas.graph)) else {
            return;
        };
        if chosen.is_some() {
            shade(canvas, part);
        }
        for (is_first, name, frame) in [
            (true, "Start of your curve", part.first),
            (false, "End of your curve", part.last),
        ] {
            let hint = "Drag to fit another part of the graph.";
            if let Some(to) = canvas.handle(name, hint, frame) {
                let part = unless_whole(moved(part, is_first, to), canvas.graph);
                self.part = Some((place(session), part));
            }
        }
    }

    fn graph_lines(&self, session: &Session) -> Vec<GraphLine> {
        if self.why_not(session).is_some() {
            return Vec::new();
        }
        let Some(Ok(question)) = self.question(session) else {
            return Vec::new();
        };
        let found = self.answer(&question);
        let found = found.and_then(|answered| answered.found.as_ref().ok());
        let line = found.map(|found| GraphLine {
            name: LINE.into(),
            points: found.line.clone(),
        });
        line.into_iter().collect()
    }

    fn readings(&mut self, ui: &mut Ui, session: &mut Session) {
        self.show(ui, session);
    }

    fn part_of_picture(&mut self, session: &Session) -> Option<PartOfPicture> {
        let graph = session.graph();
        let part = self.part(session, &graph).or_else(|| Part::whole(&graph))?;
        let question = self.question(session)?.ok()?;
        let found = self.answer(&question)?.found.as_ref().ok()?;
        let names = model::parse(&question.equation).ok()?.parameters;
        let equation = format!("{} = {}", question.quantity.symbol(), question.equation);
        let numbers = words::numbers(&names, &question, found);
        let readings = [equation].into_iter().chain(numbers);
        let remarks = words::remarks(session, &question, found);
        session.part_of_picture([part.first, part.last], readings, &remarks)
    }

    fn hear(&mut self, _session: &mut Session, answer: Result<Answer, String>) {
        let asked = self.asked.take();
        match answer {
            Ok(answer) => {
                if let Some(answered) = answer.downcast_ref::<Answered>() {
                    self.keep(Arc::new(answered.clone()));
                }
            }
            Err(why) => {
                if let Some(question) = asked {
                    self.keep(Arc::new(Answered {
                        question,
                        found: Err(why),
                    }));
                }
            }
        }
    }
}
