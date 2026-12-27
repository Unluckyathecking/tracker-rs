//! The practical with two objects that collide. It is led like the others, but fits no curve.

mod model;
mod words;

use super::small;
use crate::model::{Listed, Session, Step, Tool};
use crate::ui::theme::{is_short, palette};
use crate::ui::{CallBack, is_meant, main_button};
use eframe::egui::{Button, CollapsingHeader, RichText, TextEdit, Ui};
use model::{Now, Stage, Weighed, mass};
use std::cell::RefCell;
use std::rc::Rc;
use tracker_core::geom::Measured;
use tracker_core::notation::{self, written};
use tracker_core::practicals::momentum::{
    Answer, EQUATION, FILM, HOW, Meeting, Moment, NAME, Outcome, REASONS, Sides,
};
use tracker_core::practicals::{FILM as ALWAYS, Kind};

pub use model::{Own, is_chosen};

const EXAMPLE: &str = "200 g";
const EXAMPLE_HALF: &str = "1 g";

/// A box with something in it that is not in the project, or not yet.
struct Typed {
    /// The lasting number of the object.
    object: u32,
    is_half: bool,
    text: String,
    refused: Option<String>,
}

/// What the steps were last read from: the project, the object on show, and whether points
/// are still arriving.
type State = (u64, u32, bool);

#[derive(Default)]
pub struct Colliding {
    typed: Vec<Typed>,
    /// The step that the student was last sent away to do.
    sent: Option<Stage>,
    /// Looking for the collision takes too long to do it in every frame.
    seen: RefCell<Option<(State, Rc<Now>)>>,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl Typed {
    /// Put it in the project. What cannot be read stays in its box, with the reason.
    fn take(&mut self, session: &mut Session) -> bool {
        self.refused = self.save(session).err();
        self.refused.is_none()
    }

    fn save(&self, session: &mut Session) -> Result<(), String> {
        let objects = session.objects().iter();
        let mut object = objects.filter(|object| object.number == self.object);
        // Undo can take it away while something is typed.
        let Some(object) = object.next().cloned() else {
            return Ok(());
        };
        let own = super::model::Guide::of(session)?.momentum;
        let before = mass(session, &own, &object);
        let text = self.text.trim();
        let read = |example| {
            // Without it 200 could be grams for one and kilograms for the other.
            if text.ends_with(|c: char| c.is_ascii_digit()) {
                return Err(format!("Type the unit too, such as {example}."));
            }
            super::model::read(Kind::Mass, text, example)
        };
        let after = match (self.is_half, before) {
            (false, _) if text.is_empty() => None,
            (false, before) => {
                let value = read(EXAMPLE)?;
                let half = before.map_or(0.0, |mass| mass.half);
                if half >= value {
                    return Err(TOO_WIDE.into());
                }
                Some(Weighed { value, half })
            }
            (true, None) if text.is_empty() => None,
            (true, None) => return Err("Type the mass itself first.".into()),
            (true, Some(mass)) => {
                let half = match text {
                    "" | "0" => 0.0,
                    _ => read(EXAMPLE_HALF)?,
                };
                if half >= mass.value {
                    return Err(TOO_WIDE.into());
                }
                Some(Weighed { half, ..mass })
            }
        };
        if after == before {
            return Ok(());
        }
        Own::change(session, "mass of an object", |own| {
            match after {
                Some(mass) => own.masses.insert(object.number, mass),
                None => own.masses.remove(&object.number),
            };
        })
    }
}

const TOO_WIDE: &str = "The ± has to be smaller than the mass.";

impl Colliding {
    fn now(&self, session: &Session) -> Rc<Now> {
        let state = (
            session.revision(),
            session.chosen_object().number,
            session.is_settled(),
        );
        let mut seen = self.seen.borrow_mut();
        if let Some((of, now)) = &*seen
            && *of == state
        {
            return now.clone();
        }
        let now = Rc::new(Now::of(session));
        *seen = Some((state, now.clone()));
        now
    }

    /// Everything typed so far, with each mass before its ±.
    pub fn take_all(&mut self, session: &mut Session) {
        self.typed.sort_by_key(|typed| typed.is_half);
        self.typed.retain_mut(|typed| !typed.take(session));
    }

    pub fn enter(&mut self) {
        self.sent = None;
    }

    pub fn leave(&mut self, session: &mut Session) {
        self.take_all(session);
        self.typed.clear();
        self.problem = None;
        // Who closes it to do the step in hand is on the way as well.
        self.sent = self.sent.or_else(|| self.now(session).next());
    }

    /// Whether a mass that was typed cannot be read. The one before it is not the right one.
    fn is_refused(&self) -> bool {
        self.typed.iter().any(|typed| typed.refused.is_some())
    }

    pub fn hint(&self, session: &Session) -> String {
        let now = self.now(session);
        let refused = self.is_refused().then_some(Stage::Masses);
        let Some(stage) = now.next().or(refused) else {
            return "All steps are done. Read what stands beside the result too.".into();
        };
        let place = now.steps.iter().position(|(s, _)| *s == stage);
        let place = place.map_or(0, |place| place + 1);
        let name = words::name(stage);
        format!("Step {place} of {}: {name}.", now.steps.len())
    }

    pub fn calls_back(&self, session: &Session) -> CallBack {
        let now = self.now(session);
        // Ten points are enough for a step, but a hand that is marking should go on.
        let is_marking = session.is_settled() && session.tool() == Some(Tool::Mark);
        let is_done = self.sent.is_some_and(|stage| now.is_done(stage));
        let is_next = is_done && !is_marking;
        CallBack {
            name: if is_next { "Next step" } else { "Guide" },
            hint: "Go back to the guided practical.",
            is_next,
        }
    }

    pub fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let (now, before) = (self.now(session), session.revision());
        ui.label(RichText::new(NAME).strong());
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        if now.is_crowded {
            small(ui, words::CROWDED);
        }
        let is_whole = now.next().is_none();
        let is_refused = self.is_refused();
        if is_whole && is_refused {
            ui.label(RichText::new(words::REFUSED).color(palette(ui).on_alert));
            self.masses(ui, session, &now);
        } else if is_whole {
            result(ui, session, &now);
        }
        self.steps(ui, session, &now);
        if !now.is_done(Stage::Other) {
            film(ui);
        }
        if is_whole {
            self.moment(ui, session, &now);
            if !is_refused {
                self.masses(ui, session, &now);
            }
            how(ui, session, &now);
        }
        if session.revision() != before {
            ui.ctx().request_repaint();
        }
    }

    /// Every step in a line, and what to do now in full.
    fn steps(&mut self, ui: &mut Ui, session: &mut Session, now: &Now) {
        let Some(next) = now.next() else {
            return;
        };
        let weak = palette(ui).weak;
        // There the strip above says how far it is.
        let has_room = !is_short(ui);
        for (k, (stage, is_done)) in now.steps.iter().enumerate() {
            let name = format!("{}. {}", k + 1, words::name(*stage));
            if *stage == next {
                ui.label(RichText::new(name).strong());
                self.step(ui, session, now, *stage);
            } else if *is_done && has_room {
                ui.label(RichText::new(format!("{name}: done")).color(weak));
            } else if has_room {
                ui.label(RichText::new(name).color(weak));
            }
        }
    }

    fn step(&mut self, ui: &mut Ui, session: &mut Session, now: &Now, stage: Stage) {
        let alert = palette(ui).on_alert;
        match stage {
            Stage::Film => {}
            Stage::Length => {
                ui.label(words::task(stage));
                if let Some(why) = now.length_problem {
                    ui.label(RichText::new(why).color(alert));
                }
                if main_button(ui, "Go and set it").clicked() {
                    self.sent = Some(stage);
                    session.go_to(Step::Length);
                }
            }
            Stage::One | Stage::Other => self.object(ui, session, now, stage),
            Stage::Masses => {
                ui.label(words::task(stage));
                self.masses(ui, session, now);
            }
            Stage::Moment => {
                if let Some(
                    Ok(Meeting {
                        sides: Err(why), ..
                    })
                    | Err(why),
                ) = &now.meeting
                {
                    ui.label(RichText::new(why).color(alert));
                }
                ui.label(words::task(stage));
                self.moment(ui, session, now);
                for (object, _) in &now.pair {
                    let Some(frame) = now.to_mark(session, object.place) else {
                        continue;
                    };
                    let button = ui.button(format!("Mark more of {}", object.name));
                    let hint = "Goes to where points are missing. Click its middle in each frame \
                                that comes up.";
                    if button.on_hover_text(hint).clicked() {
                        self.sent = Some(stage);
                        session.choose_object(object.place);
                        session.go_to(Step::Object);
                        session.show(frame);
                        session.use_tool(Some(Tool::Mark));
                    }
                }
            }
        }
        ui.add_space(6.0);
    }

    fn object(&mut self, ui: &mut Ui, session: &mut Session, now: &Now, stage: Stage) {
        ui.label(words::task(stage));
        let begun = now.object(stage);
        if let Some((object, count)) = begun {
            let told = match stage {
                Stage::Other => format!(
                    "So far {} have a point of both, and {count} have one of {}.",
                    frames(now.shared),
                    object.name
                ),
                _ => format!("So far {} have a point of {}.", frames(*count), object.name),
            };
            ui.label(told);
        }
        let mut wants = None;
        if main_button(ui, words::HAND).clicked() {
            wants = Some(Tool::Mark);
        }
        let hint = "Quicker, but the ± is then not known.";
        if ui.button(words::FOLLOW).on_hover_text(hint).clicked() {
            wants = Some(Tool::Follow);
        }
        let Some(tool) = wants else {
            return;
        };
        self.sent = Some(stage);
        if let Some((object, _)) = begun {
            if tool == Tool::Mark {
                return mark_on(session, object.place);
            }
            session.choose_object(object.place);
        } else {
            let mut empty = session.objects().iter().filter(|object| !object.has_marks);
            match empty.next().map(|object| object.place) {
                Some(place) => session.choose_object(place),
                None => session.add_object(),
            }
        }
        session.go_to(Step::Object);
        if let (Stage::Other, None, Some((first, _))) = (stage, begun, now.pair.first()) {
            // Where the first one begins, or few frames would have both.
            let marks = &session.project().objects[first.place].marks;
            if let Some(frame) = marks.keys().next().copied() {
                session.show(frame);
            }
        }
        match tool {
            Tool::Mark => session.mark_by_hand(),
            tool => session.use_tool(Some(tool)),
        }
    }

    fn masses(&mut self, ui: &mut Ui, session: &mut Session, now: &Now) {
        for (object, _) in &now.pair {
            let mass = mass(session, &now.own, object);
            self.field(ui, session, object, mass, false);
            self.field(ui, session, object, mass, true);
        }
    }

    /// A box that shows what is saved until something is typed.
    fn field(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        object: &Listed,
        mass: Option<Weighed>,
        is_half: bool,
    ) {
        let (name, hint, saved) = if is_half {
            let half = mass.map(|mass| mass.half).filter(|half| *half > 0.0);
            let name = format!("± on the mass of {}", object.name);
            (name, EXAMPLE_HALF, half)
        } else {
            let name = format!("Mass of {}", object.name);
            (name, EXAMPLE, mass.map(|mass| mass.value))
        };
        let is_this = |typed: &Typed| typed.object == object.number && typed.is_half == is_half;
        let typed = self.typed.iter().find(|typed| is_this(typed));
        let turn = notation::now().units.turn("kg");
        let saved = || {
            saved
                .map(|mass| written(&format!("{} {}", turn.value(mass), turn.unit)))
                .unwrap_or_default()
        };
        let mut text = typed.map_or_else(saved, |typed| typed.text.clone());
        let field = ui
            .horizontal_wrapped(|ui| {
                let label = ui.label(name);
                let field = TextEdit::singleline(&mut text)
                    .id_salt(("mass in the guide", object.number, is_half))
                    .hint_text(format!("e.g. {hint}"))
                    .desired_width(90.0);
                ui.add(field).labelled_by(label.id)
            })
            .inner;
        if field.changed() {
            self.typed.retain(|typed| !is_this(typed));
            self.typed.push(Typed {
                object: object.number,
                is_half,
                text,
                refused: None,
            });
        }
        if field.lost_focus() {
            self.take_all(session);
        }
        let refused = self.typed.iter().find(|typed| is_this(typed));
        if let Some(why) = refused.and_then(|typed| typed.refused.as_ref()) {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
    }

    /// When they collide, and how to put that right.
    fn moment(&mut self, ui: &mut Ui, session: &mut Session, now: &Now) {
        let Some(Ok(meeting)) = &now.meeting else {
            return;
        };
        if let Ok(sides) = &meeting.sides {
            ui.add_space(4.0);
            ui.label(between(session, sides));
            if ui.button("Show the collision").clicked() {
                let [last, first] = sides.gap();
                session.pause();
                session.show(now.moment.touch.unwrap_or(last.midpoint(first)));
            }
        }
        let frame = session.frame();
        let hint = "Use this if the moment that was found is wrong.";
        if ui.button(words::TOUCH).on_hover_text(hint).clicked() {
            let touch = Some(frame);
            self.change(session, now, Moment { touch, apart: 0 });
        }
        if meeting.sides.is_ok() {
            let button = ui.add_enabled(meeting.has_more, Button::new(words::APART));
            let hint = "Use this if they still touch in a frame that is used.";
            if button.on_hover_text(hint).clicked() {
                let apart = now.moment.apart + 1;
                self.change(
                    session,
                    now,
                    Moment {
                        apart,
                        ..now.moment
                    },
                );
            }
        }
        let is_own = now.moment != Moment::default();
        if is_own && ui.button(words::FIND).clicked() {
            self.change(session, now, Moment::default());
        }
    }

    fn change(&mut self, session: &mut Session, now: &Now, to: Moment) {
        if let Some(pair) = now.numbers() {
            let change = |own: &mut Own| own.set_moment(pair, to);
            self.problem = Own::change(session, "moment of the collision", change).err();
        }
    }
}

/// `1 frame` or `2 frames`.
fn frames(count: usize) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{count} frame{s}")
}

fn between(session: &Session, sides: &Sides) -> String {
    let [from, last] = sides.before.map(|frame| session.clock(frame));
    let [first, to] = sides.after.map(|frame| session.clock(frame));
    format!(
        "They touch between {last} and {first}. Used are the points from {from} to {last}, and \
         from {first} to {to}."
    )
}

/// Go on by hand after the last point of an object.
fn mark_on(session: &mut Session, place: usize) {
    session.choose_object(place);
    session.go_to(Step::Object);
    let marks = &session.project().objects[place].marks;
    if let Some(last) = marks.keys().next_back().copied() {
        session.show(last);
    }
    session.use_tool(Some(Tool::Mark));
    session.skip();
}

fn film(ui: &mut Ui) {
    CollapsingHeader::new("Hints for filming").show(ui, |ui| {
        for hint in FILM.iter().chain(ALWAYS) {
            small(ui, &format!("• {hint}"));
        }
    });
}

/// What came out, and all that speaks against it.
fn result(ui: &mut Ui, session: &mut Session, now: &Now) {
    let alert = palette(ui).on_alert;
    let meeting = match &now.meeting {
        Some(Ok(meeting)) => meeting,
        Some(Err(why)) => {
            ui.label(RichText::new(why).color(alert));
            return;
        }
        None => return,
    };
    let outcome = match &meeting.outcome {
        Some(Ok(outcome)) => outcome,
        Some(Err(why)) => {
            ui.label(RichText::new(why).color(alert));
            return;
        }
        None => return,
    };
    ui.label(RichText::new(outcome.sentence()).strong());
    for doubt in meeting.doubts.iter().chain(&meeting.warnings) {
        ui.label(RichText::new(doubt).color(alert));
    }
    numbers(ui, outcome);
    for note in &meeting.notes {
        small(ui, note);
    }
    small(ui, outcome.both_ways().unwrap_or_default());
    small(ui, session.left_out().unwrap_or_default());
    let is_exact = |(object, _): &(Listed, usize)| {
        mass(session, &now.own, object).is_some_and(|mass| mass.half == 0.0)
    };
    if !meeting.is_followed && now.pair.iter().any(is_exact) {
        small(ui, words::EXACT);
    }
    let wants_reasons = matches!(outcome.answer, Answer::Beyond | Answer::TooWide);
    CollapsingHeader::new("Usual reasons for a difference")
        // It opens by itself when they are wanted, even if it was closed before.
        .id_salt(("reasons", wants_reasons))
        .default_open(wants_reasons || !is_short(ui))
        .show(ui, |ui| {
            for reason in REASONS {
                small(ui, &format!("• {reason}"));
            }
        });
    if meeting.is_followed {
        by_hand(ui, session, now);
    }
}

/// The way to a ± for objects that were followed.
fn by_hand(ui: &mut Ui, session: &mut Session, now: &Now) {
    let is_followed = |object: &Listed| {
        let marks = &session.project().objects[object.place].marks;
        marks.values().any(|mark| mark.run.is_some())
    };
    let objects = now.pair.iter().map(|(object, _)| object);
    let followed: Vec<Listed> = objects.filter(|o| is_followed(o)).cloned().collect();
    for object in followed {
        let button = ui.button(format!("Mark {} by hand instead", object.name));
        let hint = "Its points are taken away, to click them yourself. Undo brings them back.";
        if is_meant(&button.on_hover_text(hint)) {
            session.restart_object(object.place);
            session.mark_by_hand();
        }
    }
}

/// The momentum and the energy before and after.
fn numbers(ui: &mut Ui, outcome: &Outcome) {
    let is_known = outcome.answer != Answer::NotKnown;
    let told = |value: Measured, unit| words::told(value, unit, is_known);
    let collision = &outcome.collision;
    let (before, after) = (&collision.before.total, &collision.after.total);
    let change = &collision.momentum_change;
    small(ui, words::SIGN);
    let along = [
        ("x", before.momentum.x, after.momentum.x, change.x),
        ("y", before.momentum.y, after.momentum.y, change.y),
    ];
    for (axis, before, after, change) in along {
        let change = words::difference(change, [before, after]);
        ui.add_space(4.0);
        ui.label(RichText::new(format!("Momentum of both along {axis}")).underline());
        ui.label(format!("Before: {}", told(before, words::MOMENTUM)));
        ui.label(format!("After: {}", told(after, words::MOMENTUM)));
        ui.label(format!("Difference: {}", told(change, words::MOMENTUM)));
    }
    ui.add_space(4.0);
    ui.label(RichText::new("Kinetic energy of both").underline());
    let energy = |value| told(value, words::ENERGY);
    ui.label(format!("Before: {}", energy(before.kinetic_energy)));
    ui.label(format!("After: {}", energy(after.kinetic_energy)));
    let kinetic = &collision.kinetic_energy;
    let lost = if kinetic.change.value > 0.0 {
        "Gained"
    } else {
        "Lost"
    };
    let percent = kinetic.percent.map(words::size);
    let percent = percent.map(|percent| format!(", which is {}", told(percent, "%")));
    let size = energy(words::size(kinetic.change));
    ui.label(format!("{lost}: {size}{}", percent.unwrap_or_default()));
    small(ui, outcome.energy_sentence());
}

/// Below what there is to do, as it is long.
fn how(ui: &mut Ui, session: &Session, now: &Now) {
    let is_followed = matches!(&now.meeting, Some(Ok(meeting)) if meeting.is_followed);
    ui.add_space(4.0);
    CollapsingHeader::new("How it was worked out")
        .default_open(!is_short(ui))
        .show(ui, |ui| {
            ui.label(RichText::new(EQUATION).strong());
            small(ui, HOW);
            small(ui, words::OTHER_TOOL);
            if !is_followed {
                small(ui, &session.analysis().beyond_uncertainties());
            }
        });
}

#[cfg(test)]
mod tests;
