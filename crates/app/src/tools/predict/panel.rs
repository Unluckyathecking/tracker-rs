//! What stands under the graph: how far the model is from the points, and all that can be
//! changed about it.

use super::Predict;
use super::model::{self, Begin, Made};
use super::words;
use crate::model::{Session, tidy_unit};
use crate::ui::theme::{is_short, palette};
use crate::ui::{is_meant, say};
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{
    Button, ComboBox, DragValue, Id, Key, Modifiers, RichText, TextEdit, Ui, UiBuilder,
};
use std::cell::Cell;
use tracker_core::notation;
use tracker_core::predict::{Law, READY, START, Wrong};

/// Longer than anything that is taken, so that what is pasted is refused and not cut.
const MOST_TYPED: usize = 2 * model::LONGEST_FORMULA;

/// Room for a number of the start, with its name and unit.
const WIDTH: f32 = 140.0;

/// Formulas as they were typed.
pub struct Typed {
    /// The model that they are for. Anything else that has changed it since comes first.
    of: Made,
    formulas: [String; 2],
    refused: Option<Wrong>,
}

impl Typed {
    /// Put them in the project, unless they cannot be read.
    pub fn take(&mut self, session: &mut Session) -> bool {
        let is_same = |now: &Made| now.object == self.of.object && is_said_alike(now, &self.of);
        if !model::made(session).as_ref().is_some_and(is_same) {
            return true;
        }
        let formulas = self.formulas.each_ref().map(String::as_str);
        self.refused = model::write(session, self.of.law, formulas).err();
        self.refused.is_none()
    }
}

/// What to say of the axes to someone whose formulas need y straight up.
pub(super) fn doubt_of_up(session: &Session) -> Option<&'static str> {
    let calibration = &session.project().calibration;
    let angle = calibration.angle;
    if angle.sin().abs() > 1e-3 || angle.cos() < 0.0 {
        Some(words::TURNED)
    } else {
        // Their angle says nothing then, as a rectangle can lie on a slope.
        calibration
            .has_rectangle()
            .then_some(words::ALONG_RECTANGLE)
    }
}

fn is_said_alike(a: &Made, b: &Made) -> bool {
    (a.law, &a.formulas) == (b.law, &b.formulas)
}

impl Predict {
    pub(super) fn show(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Some(why) = &self.problem {
            say(ui, why, true);
        }
        let Some(made) = model::made(session) else {
            self.begin(ui, session);
            return;
        };
        // In a low window what is changed most comes first, with what came of it.
        let is_low = is_short(ui);
        let has_numbers = !made.numbers.is_empty();
        if is_low && has_numbers {
            self.numbers(ui, session, &made);
        } else if is_low {
            self.start(ui, session, &made);
        }
        self.result(ui, session, &made);
        ui.add_space(4.0);
        self.choose(ui, session, &made);
        if !is_low {
            self.numbers(ui, session, &made);
        }
        self.formulas(ui, session, &made);
        if !is_low || has_numbers {
            self.start(ui, session, &made);
        }
        if std::mem::take(&mut self.is_let_go) {
            session.settle();
        }
        ui.add_space(4.0);
        self.notes(ui, session, &made);
        if is_meant(&ui.button("Remove model")) {
            self.typed = None;
            self.problem = model::remove(session).err();
        }
    }

    fn begin(&mut self, ui: &mut Ui, session: &mut Session) {
        ui.label("Choose a model to begin with. You can change all of it.");
        ui.horizontal_wrapped(|ui| {
            for ready in &READY {
                if ui.button(ready.name).clicked() {
                    self.problem = model::choose(session, ready).err();
                }
            }
        });
        say(ui, words::NOT_MEASURED, false);
    }

    fn result(&mut self, ui: &mut Ui, session: &mut Session, made: &Made) {
        let mut is_stale = false;
        match &*self.look(session) {
            Some(Ok(work)) => {
                for (text, is_warning) in words::verdict(work) {
                    if is_warning {
                        ui.label(RichText::new(text).color(palette(ui).on_alert));
                    } else {
                        ui.label(text);
                    }
                }
                is_stale = work.is_stale;
                if let Some(doubt) = doubt_of_up(session).filter(|_| made.needs_y_up()) {
                    ui.label(doubt);
                }
                let told = [words::distances(session, work), words::here(session, work)];
                for text in told.into_iter().flatten() {
                    ui.label(text);
                }
                for (text, _) in words::notes(session, work).iter().filter(|(_, w)| *w) {
                    say(ui, text, true);
                }
            }
            Some(Err(why)) => {
                say(ui, why, true);
            }
            None => {}
        }
        if is_stale {
            say(ui, words::STALE, true);
            if ui.button("The numbers are right").clicked() {
                self.problem = model::keep_numbers(session).err();
            }
        }
        let analysis = session.analysis();
        if let Some(doubt) = &analysis.distance_doubt {
            say(ui, doubt, true);
        }
        for doubt in analysis.doubts.iter().filter(|doubt| doubt.is_warning()) {
            say(ui, &doubt.to_string(), true);
        }
        match session.to_check().len() {
            0 => {}
            1 => {
                say(ui, "1 place is still to check.", true);
            }
            n => {
                say(ui, &format!("{n} places are still to check."), true);
            }
        }
    }

    /// Which ready-made model it is, and what its formulas are for.
    fn choose(&mut self, ui: &mut Ui, session: &mut Session, made: &Made) {
        let ready = made.ready();
        ui.horizontal_wrapped(|ui| {
            let combo = ComboBox::from_id_salt("ready-made model")
                .selected_text(ready.map_or("Own formulas", |ready| ready.name));
            let combo = combo.show_ui(ui, |ui| {
                for other in &READY {
                    let is_this = ready.is_some_and(|ready| ready.name == other.name);
                    if ui.selectable_label(is_this, other.name).clicked() && !is_this {
                        self.typed = None;
                        self.problem = model::choose(session, other).err();
                    }
                }
            });
            combo.response.accessible_name("Ready-made model");
            let combo = ComboBox::from_id_salt("what the formulas give")
                .selected_text(words::law(made.law));
            let combo = combo.show_ui(ui, |ui| {
                for law in [Law::Place, Law::Acceleration, Law::Force] {
                    let is_this = law == made.law;
                    let choice = ui.selectable_label(is_this, words::law(law));
                    if choice.clicked() && !is_this {
                        self.typed = None;
                        self.problem = model::give(session, law).err();
                    }
                }
            });
            combo.response.accessible_name("What the formulas give");
        });
        if let Some(ready) = ready {
            say(ui, ready.about, false);
        }
    }

    fn numbers(&mut self, ui: &mut Ui, session: &mut Session, made: &Made) {
        let ready = made.ready();
        for (k, number) in made.numbers.iter().enumerate() {
            let about = ready.and_then(|ready| ready.about(&number.name));
            let unit = about.map(|about| tidy_unit(&about.sort.unit(&made.lengths_in)));
            ui.horizontal_wrapped(|ui| {
                let changed = self.number(ui, &number.name, number.value);
                if let Some(value) = changed {
                    let mut made = made.clone();
                    made.numbers[k].value = value;
                    self.problem = model::adjust(session, made).err();
                }
                if let Some(unit) = &unit {
                    ui.label(unit);
                }
                if let Some(about) = about {
                    say(ui, about.words, false);
                }
            });
        }
    }

    /// A number to drag or to type. Returns what it has been changed to.
    fn number(&mut self, ui: &mut Ui, name: &str, value: f64) -> Option<f64> {
        let label = ui.label(format!("{name} ="));
        let mut now = value;
        let is_unread = Cell::new(false);
        // Each point on the screen is a two-hundredth of it or less.
        let step = if value == 0.0 {
            0.01
        } else {
            0.005 * 10f64.powf(value.abs().log10().floor().clamp(-12.0, 12.0))
        };
        let field = DragValue::new(&mut now)
            .speed(step)
            .update_while_editing(false)
            .custom_formatter(|value, _| words::typed(value))
            .custom_parser(|text| {
                let read = words::read(text);
                is_unread.set(read.is_none());
                read
            });
        // The lines above it come and go with the number, which must not end a drag.
        let own = UiBuilder::new().scope_id(Id::unique(("number of the model", name)));
        let field = ui.scope_builder(own, |ui| ui.add(field)).inner;
        let field = field.labelled_by(label.id);
        if is_unread.get() {
            self.problem = Some(words::NOT_A_NUMBER.into());
        } else if now != value || field.gained_focus() {
            self.problem = None;
        }
        // The box may show fewer digits than there are, and leaving it changes nothing.
        let is_new = words::typed(now) != words::typed(value) && model::is_right(now);
        // A drag is one step to undo, however long it is.
        self.is_let_go |= field.drag_stopped() || (is_new && !field.dragged());
        is_new.then_some(now)
    }

    fn formulas(&mut self, ui: &mut Ui, session: &mut Session, made: &Made) {
        let is_same =
            |typed: &Typed| typed.of.object == made.object && is_said_alike(&typed.of, made);
        self.typed = self.typed.take().filter(is_same);
        let mut texts = match &self.typed {
            Some(typed) => typed.formulas.clone(),
            None => made.formulas.clone(),
        };
        let (mut is_done, mut is_enter) = (false, false);
        let mut ids = [Id::NULL; 2];
        for (k, name) in words::left_side(made.law).into_iter().enumerate() {
            let field = ui
                .horizontal(|ui| {
                    let label = ui.label(name);
                    let field = TextEdit::singleline(&mut texts[k])
                        .id_salt(("formula of the model", k))
                        .char_limit(MOST_TYPED)
                        .desired_width(f32::INFINITY);
                    ui.add(field).labelled_by(label.id)
                })
                .inner;
            ids[k] = field.id;
            if field.changed() {
                self.typed = Some(Typed {
                    of: made.clone(),
                    formulas: texts.clone(),
                    refused: None,
                });
            }
            if field.lost_focus() {
                is_done = true;
                // Or it would also mean something to the rest of the window.
                is_enter |= ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            }
            let refused = self.typed.as_ref().and_then(|typed| typed.refused.as_ref());
            if let Some(wrong) = refused.filter(|wrong| wrong.formula == k) {
                say(ui, &format!("{} {}", wrong.why, words::KEPT), true);
            }
        }
        if is_done && let Some(typed) = &mut self.typed {
            if typed.take(session) {
                self.typed = None;
            } else if let Some(wrong) = &typed.refused
                && let Some(at) = wrong.at
            {
                let id = ids[wrong.formula];
                let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                let range = CCursorRange::one(CCursor::new(at));
                state.cursor.set_char_range(Some(range));
                TextEdit::store_state(ui.ctx(), id, state);
                if is_enter {
                    ui.memory_mut(|memory| memory.request_focus(id));
                }
            }
            ui.ctx().request_repaint();
        }
    }

    /// Where it begins, with only the parts that make a difference.
    fn start(&mut self, ui: &mut Ui, session: &mut Session, made: &Made) {
        let uses = made.parse().map_or([true; 5], |model| model.uses());
        let length = &made.lengths_in;
        let speed = tidy_unit(&format!("{length}/s"));
        let units = ["s", length, length, &speed, &speed];
        ui.horizontal_wrapped(|ui| {
            ui.label("Start:");
            for k in (0..5).filter(|k| uses[*k]) {
                // The name, the box and the unit stay on one line.
                if ui.available_size_before_wrap().x < WIDTH {
                    ui.end_row();
                }
                let changed = self.number(ui, START[k], made.start.values()[k]);
                ui.label(units[k]);
                if let Some(value) = changed {
                    let mut made = made.clone();
                    made.begin = Begin::Typed;
                    let start = &mut made.start;
                    *match k {
                        0 => &mut start.time,
                        1 => &mut start.place.x,
                        2 => &mut start.place.y,
                        3 => &mut start.velocity.x,
                        _ => &mut start.velocity.y,
                    } = value;
                    self.problem = model::adjust(session, made).err();
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (words, hint, frame) in [
                (
                    "Start at first point",
                    "Take the time, the place and the speed of the first point.",
                    None,
                ),
                (
                    "Start at this frame",
                    "Take the time, the place and the speed of the point in this frame.",
                    Some(session.frame()),
                ),
            ] {
                let button = Button::new(RichText::new(words).small());
                if ui.add(button).on_hover_text(hint).clicked() {
                    self.problem = model::set_start(session, frame).err();
                }
            }
        });
    }

    fn notes(&self, ui: &mut Ui, session: &Session, made: &Made) {
        if let Some(Ok(work)) = &*self.look(session) {
            for (text, _) in words::notes(session, work).iter().filter(|(_, w)| !*w) {
                say(ui, text, false);
            }
        }
        let not_covered = &session.analysis().not_covered;
        if !not_covered.is_empty() {
            say(ui, not_covered, false);
        }
        say(ui, words::NOT_MEASURED, false);
        if session.has_several() {
            let name = &session.chosen_object().name;
            let told = format!("This model is for {name} only. Each object can have its own.");
            say(ui, &told, false);
        }
        say(ui, &words::names(made.law, &made.lengths_in), false);
        if let Some(about) = notation::in_equations() {
            say(ui, &about, false);
        }
    }
}
