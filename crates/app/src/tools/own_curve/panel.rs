//! What stands under the graph: the equation, what came of it, and what can be said of its
//! numbers.

use super::model::{self, Part, Typed, Wrong};
use super::work::Answered;
use super::{Asked, OwnCurve, words};
use crate::model::{Graph, Session};
use crate::ui::theme::is_short;
use crate::ui::{Headline, fits, is_meant, say, unbroken};
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{Button, FontId, Id, Key, Modifiers, Response, RichText, TextEdit, Ui};
use tracker_core::analysis::Quantity;
use tracker_core::notation;

/// Longer than anything that is taken, so that what is pasted is refused and not cut.
const MOST_TYPED: usize = 2 * model::LONGEST;

/// Room for the name, the box and the tick of one number.
const WIDTH: f32 = 190.0;

/// Text in a box that is not in the project, or not yet.
pub struct Draft {
    /// The object and the graph that it is for.
    of: (u32, Quantity),
    /// What the project had then. Anything else that has changed it since comes first.
    before: String,
    text: String,
    refused: Option<Wrong>,
}

impl Draft {
    fn is_for(&self, session: &Session, saved: &str) -> bool {
        self.of == place(session) && self.before == saved
    }
}

pub(super) fn place(session: &Session) -> (u32, Quantity) {
    (session.chosen_object().number, model::shown(session))
}

/// The equation in the project, or nothing.
fn saved_equation(session: &Session) -> String {
    model::typed(session).map_or(String::new(), |typed| typed.equation)
}

/// What stands in the box of a number.
fn saved_number(typed: &Typed, name: &str) -> String {
    let constant = typed.constant(name);
    constant.map_or(String::new(), |constant| words::typed(constant.value))
}

impl OwnCurve {
    /// Put what was typed into the project. An equation that cannot be read stays in its box.
    pub(super) fn take(&mut self, session: &mut Session) {
        self.take_number(session);
        if let Some(mut draft) = self.equation.take()
            && draft.is_for(session, &saved_equation(session))
        {
            if draft.text.trim() == draft.before {
                return;
            }
            let part = self.part.filter(|(of, _)| *of == place(session));
            let part = part.and_then(|(_, part)| part);
            if let Err(wrong) = model::write(session, &draft.text, part) {
                draft.refused = Some(wrong);
                self.equation = Some(draft);
            }
        }
    }

    fn take_number(&mut self, session: &mut Session) {
        let Some((name, draft)) = self.number.take() else {
            return;
        };
        let Some(typed) = model::typed(session) else {
            return;
        };
        let is_same = draft.text.trim() == draft.before;
        if is_same || !draft.is_for(session, &saved_number(&typed, &name)) {
            return;
        }
        let was_held = typed.constant(&name).is_some_and(|c| c.is_held);
        let said = match draft.text.trim() {
            "" => None,
            text => match words::read(text) {
                Some(value) => Some((value, was_held)),
                None => {
                    self.problem = Some(words::NOT_A_NUMBER.into());
                    return;
                }
            },
        };
        self.problem = model::say(session, &name, said).err();
    }

    pub(super) fn show(&mut self, ui: &mut Ui, session: &mut Session) {
        self.settle_part(ui, session);
        self.write(ui, session);
        // One place however much is in it. What comes after would lose the keyboard if the
        // number of things before it changed, as it does while a curve is fitted.
        ui.vertical(|ui| {
            if let Some(why) = &self.problem {
                say(ui, why, true);
            }
        });
        let Some(typed) = model::typed(session) else {
            self.begin(ui, session);
            return;
        };
        let asked = self.ask(session);
        let answered = match &asked {
            Asked::Done(answered) => Some(answered.clone()),
            _ => None,
        };
        ui.vertical(|ui| match &asked {
            Asked::Done(answered) => self.result(ui, session, answered),
            Asked::Working => {
                ui.label(words::WORKING);
            }
            Asked::Stale => {
                say(ui, words::STALE, true);
                if seen(ui.button("The numbers are right")).clicked() {
                    self.problem = model::keep_numbers(session).err();
                }
            }
            Asked::Wrong(why) => {
                say(ui, why, true);
            }
        });
        ui.add_space(4.0);
        self.constants(ui, session, &typed, answered.as_deref());
        self.stretch(ui, session);
        if let Some(Answered {
            question,
            found: Ok(found),
        }) = answered.as_deref()
        {
            let curve = model::parse(&question.equation);
            let names = curve.map_or(Vec::new(), |curve| curve.parameters);
            for about in words::about(&names, question, found) {
                say(ui, &about, false);
            }
            self.rest(ui, session, answered.as_deref());
        }
        if is_meant(&seen(ui.button("Remove equation"))) {
            self.equation = None;
            self.number = None;
            self.problem = model::remove(session).err();
        }
    }

    /// The box for the equation, and what is wrong with it.
    fn write(&mut self, ui: &mut Ui, session: &mut Session) {
        let saved = saved_equation(session);
        self.equation = self.equation.take().filter(|d| d.is_for(session, &saved));
        let mut text = match &self.equation {
            Some(draft) => draft.text.clone(),
            None => saved.clone(),
        };
        let symbol = model::shown(session).symbol();
        let field = ui.horizontal(|ui| {
            let label = ui.label(format!("{symbol} ="));
            let field = TextEdit::singleline(&mut text)
                .id_salt("equation of your own curve")
                .hint_text("such as A*exp(-k*t) + c")
                .char_limit(MOST_TYPED)
                .desired_width(f32::INFINITY);
            ui.add(field).labelled_by(label.id)
        });
        let field = seen(field.inner);
        if field.changed() {
            self.equation = Some(Draft {
                of: place(session),
                before: saved,
                text,
                refused: None,
            });
        }
        if field.lost_focus() {
            // Or it would also mean something to the rest of the window.
            let is_enter = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            self.take(session);
            if let Some(wrong) = self.equation.as_ref().and_then(|d| d.refused.as_ref()) {
                point_at(ui, field.id, wrong, is_enter);
            }
            ui.ctx().request_repaint();
        }
        if let Some(wrong) = self.equation.as_ref().and_then(|d| d.refused.as_ref()) {
            let kept = match model::typed(session) {
                Some(_) => format!(" {}", words::KEPT),
                None => String::new(),
            };
            say(ui, &format!("{}{kept}", wrong.why), true);
        }
    }

    fn begin(&mut self, ui: &mut Ui, session: &mut Session) {
        say(ui, words::BEGIN, false);
        ui.horizontal_wrapped(|ui| {
            for example in words::EXAMPLES {
                if seen(ui.button(example)).clicked() {
                    self.equation = Some(Draft {
                        of: place(session),
                        before: saved_equation(session),
                        text: example.into(),
                        refused: None,
                    });
                    self.take(session);
                }
            }
        });
    }

    fn result(&self, ui: &mut Ui, session: &Session, answered: &Answered) {
        let found = match &answered.found {
            Ok(found) => found,
            Err(why) => {
                say(ui, why, true);
                return;
            }
        };
        let question = &answered.question;
        let names = model::parse(&question.equation).map_or(Vec::new(), |c| c.parameters);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            let font = FontId::proportional(15.0);
            let start = ui.cursor().left();
            for number in words::numbers(&names, question, found) {
                let number = unbroken(&number);
                // A number must not be read without its uncertainty.
                let left = ui.available_size_before_wrap().x;
                if ui.cursor().left() > start && !fits(ui, &number, font.clone(), left) {
                    ui.end_row();
                }
                ui.label(RichText::new(number).font(font.clone()));
            }
        });
        let remarks = words::remarks(session, question, found);
        if let Some(headline) = Headline::new(ui, &remarks, !is_short(ui)) {
            headline.show(ui);
        }
        say(ui, &words::fit(question, found), false);
    }

    /// The remarks that the first line left out, and what no ± covers.
    fn rest(&self, ui: &mut Ui, session: &Session, answered: Option<&Answered>) {
        let Some(Answered {
            question,
            found: Ok(found),
        }) = answered
        else {
            return;
        };
        let remarks = words::remarks(session, question, found);
        let headline = Headline::new(ui, &remarks, !is_short(ui));
        let is_told = |remark| headline.as_ref().is_some_and(|line| line.tells(remark));
        for remark in remarks.iter().filter(|remark| !is_told(remark)) {
            say(ui, &remark.text, remark.is_warning);
        }
        say(ui, &session.analysis().about_uncertainties(), false);
    }

    /// Where to start looking for each number, and whether to hold it.
    fn constants(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        typed: &Typed,
        answered: Option<&Answered>,
    ) {
        let Ok(curve) = model::parse(&typed.equation) else {
            return;
        };
        let found = answered.and_then(|answered| Some((answered, answered.found.as_ref().ok()?)));
        let units = found.map(|(answered, found)| words::units(&answered.question, found));
        ui.horizontal_wrapped(|ui| {
            for (k, name) in curve.parameters.iter().enumerate() {
                // They stay on one line.
                if ui.available_size_before_wrap().x < WIDTH {
                    ui.end_row();
                }
                self.number(ui, session, typed, name);
                let unit = units.as_ref().and_then(|units| units[k].as_deref());
                let unit = unit.filter(|unit| !unit.is_empty());
                // A place even if there is none, or the tick would lose the keyboard.
                ui.scope(|ui| unit.map(|unit| ui.label(unit)));
                let constant = typed.constant(name);
                let mut is_held = constant.is_some_and(|constant| constant.is_held);
                if seen(ui.checkbox(&mut is_held, format!("Hold {name}"))).changed() {
                    self.take_number(session);
                    let now = model::typed(session);
                    let now = now.as_ref().and_then(|typed| typed.constant(name));
                    let value = now.map(|constant| constant.value);
                    let value = value.or(found.map(|(_, found)| found.fit.parameters[k].value));
                    self.problem = match value {
                        Some(value) => model::say(session, name, Some((value, is_held))).err(),
                        None => Some(format!("Type the number to hold {name} at first.")),
                    };
                }
                ui.add_space(10.0);
            }
        });
        say(ui, words::ABOUT_BOXES, false);
        if let Some(about) = notation::in_equations() {
            say(ui, &about, false);
        }
    }

    /// The box for one number.
    fn number(&mut self, ui: &mut Ui, session: &mut Session, typed: &Typed, name: &str) {
        let saved = saved_number(typed, name);
        let draft = self.number.as_ref().filter(|(of, _)| of == name);
        let draft = draft.filter(|(_, draft)| draft.is_for(session, &saved));
        let mut text = draft.map_or(saved.clone(), |(_, draft)| draft.text.clone());
        let label = ui.label(format!("{name}:"));
        let field = TextEdit::singleline(&mut text)
            .id_salt(("number of your own curve", name))
            .hint_text("any")
            .char_limit(30)
            .desired_width(58.0);
        let field = seen(ui.add(field).labelled_by(label.id));
        if field.changed() {
            self.problem = None;
            let draft = Draft {
                of: place(session),
                before: saved,
                text,
                refused: None,
            };
            self.number = Some((name.to_owned(), draft));
        }
        if field.lost_focus() {
            ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            if self.number.as_ref().is_some_and(|(of, _)| of == name) {
                self.take_number(session);
            }
            ui.ctx().request_repaint();
        }
    }

    /// Which points the curve is fitted to.
    fn stretch(&mut self, ui: &mut Ui, session: &mut Session) {
        let graph = session.graph();
        let chosen = self.part(session, &graph);
        let Some(part) = chosen.or_else(|| Part::whole(&graph)) else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            let ends = [part.first, part.last].map(|frame| session.clock(frame));
            let told = match chosen {
                Some(_) => format!("Fitted to the points from {} to {}.", ends[0], ends[1]),
                None => "Fitted to all points. Drag across the graph to use only some.".into(),
            };
            say(ui, &told, false);
            let button = Button::new(RichText::new("Use all points").small());
            if chosen.is_some() && seen(ui.add(button)).clicked() {
                self.part = None;
                self.problem = model::choose(session, None).err();
            }
        });
    }

    /// Save the part once it is let go, so that a drag is one step to undo.
    fn settle_part(&mut self, ui: &Ui, session: &mut Session) {
        if !ui.input(|i| i.pointer.any_down()) {
            self.keep_part(session);
        }
    }

    pub(super) fn keep_part(&mut self, session: &mut Session) {
        let Some((of, part)) = self.part else {
            return;
        };
        if of != place(session) {
            self.part = None;
        } else if model::typed(session).is_some() {
            self.part = None;
            self.problem = model::choose(session, part).err();
        }
    }

    /// The part chosen, as far as the graph has points for it. Nothing for the whole graph.
    pub(super) fn part(&self, session: &Session, graph: &Graph) -> Option<Part> {
        let now = self.part.filter(|(of, _)| *of == place(session));
        let part = match now {
            Some((_, part)) => part,
            None => model::typed(session)?.part,
        };
        let part = part?.on(graph)?;
        Some(part).filter(|part| Some(*part) != Part::whole(graph))
    }
}

/// Bring what the keyboard comes to into sight, as not all of the panel fits in a small
/// window.
fn seen(response: Response) -> Response {
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

/// Put the cursor at what is wrong, and the keyboard too if that was in the box.
fn point_at(ui: &Ui, id: Id, wrong: &Wrong, is_enter: bool) {
    if let Some(at) = wrong.at {
        let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let range = CCursorRange::one(CCursor::new(at));
        state.cursor.set_char_range(Some(range));
        TextEdit::store_state(ui.ctx(), id, state);
    }
    if is_enter {
        ui.memory_mut(|memory| memory.request_focus(id));
    }
}
