//! Your own data: numbers from a spreadsheet, a file or the keyboard, on a graph with their ±
//! and with a curve through them.

mod model;
mod panel;
#[cfg(test)]
mod tests;
mod work;

use super::{GraphLine, Pasted, Plugin};
use crate::model::{Answer, Session, Step, TableFile};
use eframe::egui::Ui;
use model::{KEY, Saved, Shown, on_graph};
use panel::Draft;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use tracker_core::sheet::{self, MOST_BYTES, SheetError};
use work::{Answered, Question};

const NAME: &str = "Your own data";

/// On the graph of the motion.
const LINE: &str = "Your data";

/// The step to undo.
const STEP: &str = "your own data";

/// How many answers to keep, so that undoing or going back to another curve needs no wait.
const KEPT: usize = 12;

/// Rows from which on something pasted is a whole table, and not one more row.
const A_TABLE: usize = 3;

/// A question about the curve, or why there is none.
type Posed = Result<Arc<Question>, String>;

/// All that is worked out from one state of the project.
#[derive(Clone)]
struct Kept {
    revision: u64,
    shown: Result<Rc<Shown>, String>,
    /// Nothing without a curve or without points.
    question: Option<Posed>,
}

#[derive(Default)]
pub struct OwnData {
    kept: RefCell<Option<Kept>>,
    /// The question that is being worked on.
    asked: Option<Arc<Question>>,
    /// The newest last.
    answers: Vec<Arc<Answered>>,
    /// Whether the box with the numbers is open, and whether it has the keyboard.
    is_open: bool,
    is_typing: bool,
    /// Where to put the keyboard next.
    focus: Option<panel::Focus>,
    /// What stands in a box and is not in the project.
    numbers: Option<Draft>,
    equation: Option<Draft>,
    shift: Option<Draft>,
    /// Why the last thing was not done.
    problem: Option<String>,
}

impl OwnData {
    /// It takes a while with thousands of rows, so it is kept.
    fn kept(&self, session: &Session) -> Kept {
        let revision = session.revision();
        let mut kept = self.kept.borrow_mut();
        if let Some(kept) = kept.as_ref().filter(|kept| kept.revision == revision) {
            return kept.clone();
        }
        let shown = Saved::of(session).map(Shown::of).map(Rc::new);
        let question = shown.as_ref().ok().and_then(|shown| {
            let view = shown.view.as_ref()?.as_ref().ok()?;
            let question = Question::of(shown.saved.curve.as_ref()?, view);
            Some(question.map(Arc::new))
        });
        let new = Kept {
            revision,
            shown,
            question,
        };
        kept.insert(new).clone()
    }

    fn shown(&self, session: &Session) -> Option<Rc<Shown>> {
        self.kept(session).shown.ok()
    }

    /// Change what the project keeps, as one step to undo.
    fn change(&mut self, session: &mut Session, change: impl FnOnce(&mut Saved)) {
        let done = Saved::of(session).and_then(|mut saved| {
            change(&mut saved);
            session.set_part(KEY, STEP, &saved)
        });
        self.problem = done.err();
    }

    /// Take all of a table in the place of the one before. Nothing changes if it can't be
    /// read.
    fn replace(&mut self, session: &mut Session, text: &str) {
        let text = model::tidy(text);
        if let Err(why) = sheet::read(&text, None) {
            self.problem = Some(format!("Nothing was taken. {why}"));
            return;
        }
        self.change(session, |saved| {
            saved.set_text(&text);
            saved.forget_columns();
        });
        if self.problem.is_none() {
            self.numbers = None;
            self.is_open = false;
            self.focus = Some(panel::Focus::Button);
        }
    }

    fn answer(&self, question: &Question) -> Option<&Arc<Answered>> {
        let mut answers = self.answers.iter().rev();
        answers.find(|answered| *answered.question == *question)
    }

    /// The answer. If there is none yet, somebody begins to look.
    fn ask(&mut self, session: &mut Session, question: &Arc<Question>) -> Option<Arc<Answered>> {
        if let Some(answered) = self.answer(question) {
            return Some(answered.clone());
        }
        let is_asked = self.asked.as_ref().is_some_and(|asked| asked == question);
        // Work of any kind takes the place of what is going. A file is read first.
        let is_reading = self.asked.is_none() && session.is_working(KEY);
        if !(is_reading || is_asked && session.is_working(KEY)) {
            session.start_work(question.work(KEY));
            self.asked = Some(question.clone());
        }
        None
    }

    fn keep(&mut self, answered: Arc<Answered>) {
        self.answers.push(answered);
        let old = self.answers.len().saturating_sub(KEPT);
        self.answers.drain(..old);
    }
}

impl Plugin for OwnData {
    fn key(&self) -> &'static str {
        KEY
    }

    fn name(&self) -> &'static str {
        NAME
    }

    fn about(&self) -> &'static str {
        "Paste or type numbers that are not from the video."
    }

    fn search(&self) -> &'static str {
        // Not "spreadsheet", "table" or "fit", which belong to other tools. Nor is "curve" in
        // what it is about, or it would be found by "own curve".
        "csv excel import sensor logger external outside measured hand"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        self.kept(session).shown.err()
    }

    fn enter(&mut self, session: &mut Session) {
        let is_empty = |shown: &Rc<Shown>| shown.text.is_empty();
        let has_draft = self.numbers.as_ref().is_some_and(|d| d.is_current(session));
        self.is_open = has_draft || self.shown(session).as_ref().is_some_and(is_empty);
        self.focus = self.is_open.then_some(panel::Focus::Numbers);
    }

    fn leave(&mut self, session: &mut Session) {
        // Escape and a click elsewhere come here before a box says that it is left.
        // What the project could not keep stays in the box, with the reason.
        let draft = self.numbers.take().filter(|d| d.is_current(session));
        let why = self.problem.take().filter(|_| draft.is_some());
        self.take_equation(session);
        self.take_shift(session);
        session.settle();
        self.is_typing = false;
        self.numbers = draft.and_then(|draft| draft.moved(session));
        self.problem = why;
    }

    fn hint(&self, session: &Session) -> String {
        match self.shown(session) {
            Some(shown) if shown.text.is_empty() => {
                "Copy two columns in a spreadsheet and paste them here.".into()
            }
            _ => "Choose the columns, and a curve to fit.".into(),
        }
    }

    fn paste(&mut self, session: &mut Session, text: &str, is_typing: bool) -> Pasted {
        if is_typing && !self.is_typing {
            return Pasted::Usual;
        }
        if text.len() > MOST_BYTES {
            self.problem = Some(format!("Nothing was taken. {}", SheetError::TooLong));
            return Pasted::Taken;
        }
        let shown = self.shown(session);
        let is_empty = shown.is_some_and(|shown| shown.text.trim().is_empty());
        let is_table = || {
            let read = sheet::read(&model::tidy(text), None);
            read.is_ok_and(|sheet| sheet.rows.len() >= A_TABLE && sheet.columns.len() > 1)
        };
        if is_typing && !(is_empty && self.numbers.is_none() && is_table()) {
            return Pasted::ToBox;
        }
        self.replace(session, text);
        Pasted::Taken
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        self.show(ui, session);
    }

    fn graph_lines(&self, session: &Session) -> Vec<GraphLine> {
        let line = || {
            let shown = self.shown(session)?;
            let over = shown.saved.over.as_ref()?;
            let view = shown.view.as_ref()?.as_ref().ok()?;
            let is_same = on_graph(session).0.name() == over.quantity;
            let is_shown = is_same && view.why_not_over(session).is_none();
            is_shown.then(|| GraphLine {
                name: LINE.into(),
                points: view.over(over.shift),
            })
        };
        // Without a graph there is nothing to lie over.
        let has_graph = session.step() == Step::Graph;
        has_graph.then(line).flatten().into_iter().collect()
    }

    fn hear(&mut self, session: &mut Session, answer: Result<Answer, String>) {
        let asked = self.asked.take();
        match answer {
            Ok(answer) => {
                if let Some(answered) = answer.downcast_ref::<Answered>() {
                    self.keep(Arc::new(answered.clone()));
                } else if let Some(TableFile(file)) = answer.downcast_ref::<TableFile>() {
                    let text = file.clone().and_then(|bytes| {
                        sheet::decode(&bytes).map_err(|why| format!("Nothing was taken. {why}"))
                    });
                    match text {
                        Ok(text) => self.replace(session, &text),
                        Err(why) => self.problem = Some(why),
                    }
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
