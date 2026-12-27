//! Calculated columns: a name, a unit and a formula that uses the other columns.

mod model;
mod sheet;
mod work;

use super::Plugin;
use crate::model::{Session, tidy_unit};
use crate::ui::is_meant;
use crate::ui::theme::palette;
use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::{Key, Modifiers, Response, RichText, TextEdit, Ui};
use model::{Calculated, Columns, LONGEST_FORMULA, Refused};
use sheet::Sheet;
use tracker_core::notation::{self, Units, seconds};
use tracker_core::table::Column;

/// [`Session::revision`] and the number of the chosen object.
type State = (u64, u32);

#[derive(Default)]
pub struct CalculatedColumn {
    /// What is being typed: the name, the unit and the formula.
    typed: [String; 3],
    /// The number of the column that it is to replace.
    changing: Option<u32>,
    /// Why the last change was not made.
    problem: Option<String>,
    wants_keyboard: bool,
    /// What is wrong with each column, for this state of the project and this object.
    problems: Option<(State, Vec<Option<String>>)>,
}

const FIELDS: [(&str, &str); 3] = [
    ("Column name", "e.g. KE"),
    ("Column unit", "e.g. J"),
    ("Formula", "e.g. 0.5*m*v^2"),
];

/// Longer than anything that is taken, so that what is pasted is refused and not cut.
const MOST_TYPED: usize = 2 * LONGEST_FORMULA;

const NAMES: &str = "Use t for the time, x and y for the place, vx and vy for the velocity, v for \
    the speed, ax and ay for the acceleration, a for its size, and the names of your own columns \
    and of tapes, with _ for a space. Multiply with * and write powers with ^.";

/// What it says of angles while the table shows them as they are kept, and otherwise.
const ANGLES: [&str; 2] = ["Angles are in radians.", "sin, cos and tan take radians."];

fn names() -> String {
    let has_other_units = notation::now().units != Units::default();
    format!("{NAMES} {}", ANGLES[usize::from(has_other_units)])
}

impl CalculatedColumn {
    fn form(&mut self, ui: &mut Ui, session: &mut Session) {
        let mut wants_to_save = false;
        for (k, (name, hint)) in FIELDS.into_iter().enumerate() {
            let label = ui.label(name);
            let field = TextEdit::singleline(&mut self.typed[k])
                .id_salt(("calculated column", k))
                .hint_text(hint)
                .char_limit(MOST_TYPED)
                .desired_width(f32::INFINITY);
            let field = ui.add(field).labelled_by(label.id);
            if field.changed() {
                self.problem = None;
            }
            if k == 0 && std::mem::take(&mut self.wants_keyboard) {
                field.request_focus();
            }
            let is_enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if is_enter {
                ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
                wants_to_save = true;
            }
            if k == 2 {
                self.say_problem(ui);
                ui.horizontal_wrapped(|ui| {
                    let face = match self.changing {
                        Some(_) => "Save column",
                        None => "Add column",
                    };
                    wants_to_save |= ui.button(face).clicked();
                    if self.changing.is_some() && ui.button("Keep as it was").clicked() {
                        *self = Self::default();
                    }
                });
                if wants_to_save {
                    self.save(ui, session, &field);
                }
            }
        }
    }

    fn say_problem(&self, ui: &mut Ui) {
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
    }

    fn save(&mut self, ui: &Ui, session: &mut Session, formula: &Response) {
        let typed = self.typed.each_ref().map(String::as_str);
        match Columns::save(session, self.changing, typed) {
            Ok(()) => *self = Self::default(),
            Err(Refused { why, at }) => {
                self.problem = Some(why);
                if let Some(at) = at {
                    let mut state = TextEdit::load_state(ui.ctx(), formula.id).unwrap_or_default();
                    let range = CCursorRange::one(CCursor::new(at));
                    state.cursor.set_char_range(Some(range));
                    TextEdit::store_state(ui.ctx(), formula.id, state);
                    formula.request_focus();
                }
            }
        }
        ui.ctx().request_repaint();
    }

    fn problems(&mut self, session: &Session, all: &[Calculated]) -> Vec<Option<String>> {
        let now = (session.revision(), session.chosen_object().number);
        if let Some((then, problems)) = &self.problems
            && *then == now
        {
            return problems.clone();
        }
        let ready = Sheet::new(session, all).ready.into_iter();
        let problems: Vec<_> = ready.map(|ready| Some(ready.err()?.why)).collect();
        self.problems = Some((now, problems.clone()));
        problems
    }

    fn one(&mut self, ui: &mut Ui, session: &mut Session, column: &Calculated, why: Option<&str>) {
        let name = &column.name;
        ui.separator();
        ui.label(RichText::new(name).strong());
        ui.label(format!("{} = {}", column.word(), column.formula));
        if let Some(why) = why {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        } else {
            let mut columns = session.tool_columns().iter();
            // In the first frame after a change it is not there yet.
            if let Some(made) = columns.find(|made| made.name == *name) {
                for text in readings(session, made) {
                    ui.label(text);
                }
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("Change {name}")).clicked() {
                let Calculated {
                    name,
                    unit,
                    formula,
                    ..
                } = column.clone();
                *self = Self {
                    typed: [name, unit, formula],
                    changing: Some(column.number),
                    wants_keyboard: true,
                    ..Self::default()
                };
                ui.ctx().request_repaint();
            }
            if is_meant(&ui.button(format!("Delete {name}"))) {
                self.problem = Columns::delete(session, column.number).err();
                if self.changing == Some(column.number) {
                    // What was typed may still be wanted, as a new column.
                    self.changing = None;
                }
            }
        });
    }
}

/// The value at the frame on show or else at the first point that has one, and what is
/// missing at how many points.
fn readings(session: &Session, column: &Column) -> Vec<String> {
    let rows = &session.analysis().rows;
    if rows.is_empty() {
        return vec!["It gets its values once there are points.".into()];
    }
    let values = || (0..rows.len()).map(|row| column.value(row));
    let here = rows.iter().position(|row| row.frame == session.frame());
    let here = here.filter(|&row| column.value(row).is_some());
    let shown = here.or_else(|| values().position(|value| value.is_some()));
    let mut told = Vec::new();
    if let Some((row, value)) = shown.and_then(|row| Some((row, column.value(row)?))) {
        let value = value.told(&tidy_unit(&column.unit));
        let time = rows[row].state.time;
        told.push(format!("At {}: {value}", seconds(time, 3)).replace('-', "−"));
    }
    let all = rows.len();
    let empty = values().filter(Option::is_none).count();
    if empty > 0 {
        told.push(format!(
            "No value at {empty} of {all} points. A number that the formula needs is missing there, or it divides by zero or has no answer."
        ));
    }
    let numbers = || values().flatten();
    let not_known = numbers().filter(|value| value.is_not_known()).count();
    if not_known > 0 {
        told.push(format!(
            "The uncertainty is not known at {not_known} of {all} points. The formula bends or jumps too much there for the errors, that of a column it uses is not known, or there is too much to work out."
        ));
    }
    if empty < all && not_known == 0 && numbers().all(|value| value.half().is_none()) {
        told.push(
            "No uncertainty is given, as nothing in the formula has one. Typed numbers, times and frames are taken as exact."
                .into(),
        );
    }
    told
}

impl Plugin for CalculatedColumn {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Calculated column"
    }

    fn about(&self) -> &'static str {
        "Work out a new column for the table from a formula."
    }

    fn search(&self) -> &'static str {
        "calculate formula equation force add own"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        Columns::of(session).err()
    }

    fn enter(&mut self, _session: &mut Session) {
        self.wants_keyboard = true;
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn hint(&self, _session: &Session) -> String {
        "Type a name, a unit and a formula. The column goes into the saved table.".into()
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let all = Columns::of(session).unwrap_or_default().all;
        // It may be gone after an undo.
        let is_there = |number: &u32| all.iter().any(|column| column.number == *number);
        self.changing = self.changing.filter(is_there);
        self.form(ui, session);
        let small = |text: &str| RichText::new(text).size(13.0);
        let unit = tidy_unit(session.project().calibration.unit());
        ui.label(small(&format!(
            "Lengths are in {unit} and times in s. Nothing checks that your unit fits."
        )));
        if let Some(about) = notation::in_equations() {
            ui.label(small(&about));
        }
        if notation::now().units != Units::default() {
            let all = Columns::of(session).unwrap_or_default().all;
            ui.label(small(&Sheet::new(session, &all).own_units(session, &all)));
        }
        let all = Columns::of(session).unwrap_or_default().all;
        if all.is_empty() {
            ui.label(small(&names()));
            return;
        }
        let problems = self.problems(session, &all);
        if let Some(doubt) = session.project().distance_doubt() {
            ui.label(RichText::new(doubt).color(palette(ui).on_alert));
        }
        for (column, why) in all.iter().zip(problems) {
            self.one(ui, session, column, why.as_deref());
        }
        ui.separator();
        // Their values matter more by now, and have to be in sight on a small screen.
        ui.label(small(&names()));
        ui.label(small(work::ABOUT));
        let left_out = session.analysis().not_covered.clone();
        if !left_out.is_empty() {
            ui.label(small(&left_out));
        }
    }

    fn columns(&self, session: &Session) -> Vec<Column> {
        work::columns(session)
    }
}

#[cfg(test)]
mod tests;
