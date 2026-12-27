//! One place for the units and for how numbers are written.
//!
//! The units are kept in the project. How numbers are written is the taste of a person, so the
//! program keeps that, see `native/taste.rs`.

mod model;

use crate::model::Session;
use crate::ui::{Plugin, say, theme::palette};
use eframe::egui::{ComboBox, RichText, Ui};
use model::Choices;
use std::fmt::Debug;
use tracker_core::notation::{self, Decimal, Style, Units};

/// Room for the longest choice.
const WIDTH: f32 = 128.0;

#[derive(Default)]
pub struct UnitsAndNumbers {
    problem: Option<String>,
}

/// A menu with its name before it. Returns what was chosen, if that is new.
fn menu<T: PartialEq + Debug + Clone>(
    ui: &mut Ui,
    name: &str,
    choices: &Choices<T>,
    now: &T,
) -> Option<T> {
    let mut chosen = now.clone();
    ui.horizontal_wrapped(|ui| {
        ui.label(name);
        let menu = ComboBox::from_id_salt(name)
            .width(WIDTH)
            .selected_text(model::name(choices, now));
        let menu = menu.show_ui(ui, |ui| {
            for (one, words) in choices {
                // The keyboard does not close it as the mouse does.
                if ui
                    .selectable_value(&mut chosen, one.clone(), words)
                    .clicked()
                {
                    ui.close();
                }
            }
        });
        menu.response.accessible_name(name);
    });
    (chosen != *now).then_some(chosen)
}

impl UnitsAndNumbers {
    fn units(&mut self, ui: &mut Ui, session: &mut Session) {
        ui.label(RichText::new("Units").strong());
        match session.unit() {
            Some(unit) => {
                if let Some(new) = menu(ui, "Lengths in", &model::lengths(), &unit) {
                    session.change_unit(new);
                }
            }
            None => _ = say(ui, model::NO_LENGTH, false),
        }
        let units = match model::units(session) {
            Ok(units) => units,
            Err(why) => {
                say(ui, &why, true);
                return;
            }
        };
        let mut new = units;
        if let Some(mass) = menu(ui, "Masses in", &model::masses(), &units.mass) {
            new.mass = mass;
        }
        if let Some(time) = menu(ui, "Times in", &model::times(), &units.time) {
            new.time = time;
        }
        if let Some(angle) = menu(ui, "Angles in", &model::angles(), &units.angle) {
            new.angle = angle;
        }
        if new != units {
            self.problem = model::set_units(session, new).err();
        }
        say(ui, model::WITH_PROJECT, false);
    }

    fn numbers(ui: &mut Ui) {
        ui.label(RichText::new("Numbers").strong());
        let style = model::style();
        let mut new = style;
        if let Some(decimal) = menu(ui, "Decimals with", &model::decimals(), &style.decimal) {
            new.decimal = decimal;
        }
        if let Some(figures) = menu(ui, "Figures", &model::figures(), &style.figures) {
            new.figures = figures;
        }
        if let Some(powers) = menu(ui, "Powers of ten", &model::powers(), &style.powers) {
            new.powers = powers;
        }
        if new != style {
            model::set_style(new);
            // What was drawn before this is still in the old one.
            ui.ctx().request_repaint();
        }
        say(ui, model::WITH_PROGRAM, false);
    }
}

impl Plugin for UnitsAndNumbers {
    /// What it saves has a name of its own, as the core reads it too.
    fn key(&self) -> &'static str {
        "units_and_numbers"
    }

    fn name(&self) -> &'static str {
        "Units and numbers"
    }

    fn about(&self) -> &'static str {
        "Choose units, a decimal point or comma, and how long numbers are."
    }

    fn search(&self) -> &'static str {
        "settings kg g gram kilogram second ms minute degree radian mass time angle length format \
         figures digits decimal comma point scientific notation power rounding metre cm mm"
    }

    fn is_setting(&self) -> bool {
        true
    }

    fn leave(&mut self, _session: &mut Session) {
        self.problem = None;
    }

    /// The next clip of an experiment is shown in the same units.
    fn go_along(&self, session: &mut Session, _is_instead: bool) {
        if let Ok(units) = model::units(session) {
            session.take_along(tracker_core::project::UNITS, &units);
        }
    }

    fn hint(&self, _session: &Session) -> String {
        "Choose what you want to see. Press Escape when you are done.".into()
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        self.units(ui, session);
        ui.add_space(8.0);
        Self::numbers(ui);
        ui.add_space(8.0);
        ui.label(model::examples());
        say(ui, model::ONLY_SHOWN, false);
        say(ui, model::FIGURES, false);
        let now = notation::now();
        if now.style.figures != Style::default().figures {
            say(ui, model::TABLES, false);
        }
        if now.style.decimal == Decimal::Comma {
            say(ui, model::COMMA, false);
        }
        if now.units != Units::default()
            && let Some(about) = notation::in_equations()
        {
            say(ui, &about, false);
        }
    }
}
