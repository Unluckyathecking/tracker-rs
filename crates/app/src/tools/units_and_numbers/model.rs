//! What can be chosen, and what is said about it.

use crate::model::{Session, Unit, told};
use std::fmt::Debug;
use tracker_core::geom::Measured;
use tracker_core::notation::{self, Angle, Decimal, Figures, Mass, Powers, Style, Time, Units};
use tracker_core::project::UNITS;

pub const WITH_PROJECT: &str = "Kept with this project, so everybody who opens it sees the same.";

pub const WITH_PROGRAM: &str = "Kept with the program, for every project.";

pub const ONLY_SHOWN: &str = "This changes what you see, type and save. Nothing is measured or \
    worked out in another way.";

pub const FIGURES: &str = "The ± decides how many figures mean something, so you never get more \
    than it allows. With fewer, the ± grows by what is rounded away.";

pub const TABLES: &str = "Tables keep all the figures that the ± allows. A table that you save or \
    copy has every digit.";

pub const COMMA: &str = "Saved tables have a semicolon between columns, as the comma is taken. If \
    you type 1.234, you are asked what you mean. Equations keep the point: there a comma stands \
    between the things in a list.";

pub const NO_LENGTH: &str = "Lengths get a unit when you set the length.";

/// One menu: what it says, and what that means.
pub type Choices<T> = Vec<(T, String)>;

fn named<T>(all: impl IntoIterator<Item = (T, &'static str)>) -> Choices<T> {
    all.into_iter()
        .map(|(one, name)| (one, name.into()))
        .collect()
}

pub fn lengths() -> Choices<Unit> {
    named(Unit::ALL.map(|unit| (unit, unit.symbol())))
}

pub fn masses() -> Choices<Option<Mass>> {
    named([
        (None, "kg, or g if small"),
        (Some(Mass::Kilograms), "kg"),
        (Some(Mass::Grams), "g"),
    ])
}

pub fn times() -> Choices<Time> {
    named(Time::ALL.map(|time| (time, time.symbol())))
}

pub fn angles() -> Choices<Option<Angle>> {
    named([
        (None, "what each tool has"),
        (Some(Angle::Degrees), "degrees"),
        (Some(Angle::Radians), "radians"),
    ])
}

pub fn decimals() -> Choices<Decimal> {
    named([
        (Decimal::Point, "point: 9.81"),
        (Decimal::Comma, "comma: 9,81"),
    ])
}

pub fn figures() -> Choices<Figures> {
    let mut all = named([(Figures::FromSpread, "as the ± allows")]);
    all.extend(Figures::FEWER.filter_map(|count| {
        let name = format!("{count} at most");
        Some((Figures::at_most(count)?, name))
    }));
    all
}

pub fn powers() -> Choices<Powers> {
    named([
        (Powers::WhereLong, "if very long"),
        (Powers::Always, "always"),
        (Powers::Never, "plain digits"),
    ])
}

/// What it says for the one in use.
pub fn name<T: PartialEq + Debug>(choices: &Choices<T>, now: &T) -> String {
    let chosen = choices.iter().find(|(one, _)| one == now);
    chosen.map_or(String::new(), |(_, name)| name.clone())
}

/// The units of the project, or why nothing can be chosen.
pub fn units(session: &Session) -> Result<Units, String> {
    session.part(UNITS).map_err(|why| {
        format!("{why} So times are in s, masses in kg, and angles in what each tool has.")
    })
}

/// One step to undo.
pub fn set_units(session: &mut Session, units: Units) -> Result<(), String> {
    session.set_part(UNITS, "units", &units)
}

pub fn style() -> Style {
    notation::now().style
}

pub fn set_style(style: Style) {
    notation::set_style(style);
}

/// How numbers look now: one of a usual size, and a small one.
pub fn examples() -> String {
    let speed = told(Measured::new(2.4137, 0.018), "m s⁻¹");
    let small = told(Measured::new(0.000_412_5, 0.000_006_1), "kg");
    format!("Such as {speed}, or {small}.")
        .replace(' ', "\u{a0}")
        .replace(",\u{a0}or\u{a0}", ", or ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::session;
    use tracker_core::notation::{Notation, within};

    #[test]
    fn units_are_one_step_to_undo_and_the_usual_ones_leave_no_trace() {
        let mut session = session();
        let before = session.project().clone();
        let units = Units {
            time: Time::Milliseconds,
            ..Units::default()
        };
        within(Notation::default(), || {
            set_units(&mut session, units).unwrap();
            assert_eq!(super::units(&session), Ok(units));
            set_units(&mut session, Units::default()).unwrap();
            assert_eq!(*session.project(), before);
            session.undo();
            assert_eq!(super::units(&session), Ok(units));
            session.undo();
            assert_eq!(*session.project(), before);
        });
    }

    #[test]
    fn every_choice_has_a_name_of_its_own() {
        fn check<T: PartialEq + Debug + Default>(choices: Choices<T>) {
            assert_eq!(choices[0].0, T::default(), "the usual one comes first");
            for (k, (one, name)) in choices.iter().enumerate() {
                assert_eq!(super::name(&choices, one), *name);
                assert!(choices[..k].iter().all(|(_, other)| other != name));
            }
        }
        check(masses());
        check(times());
        check(angles());
        check(decimals());
        check(figures());
        check(powers());
    }

    #[test]
    fn the_example_follows_every_choice() {
        within(Notation::default(), || {
            let usual = examples();
            assert!(
                usual.contains("2.414\u{a0}±\u{a0}0.035\u{a0}m\u{a0}s⁻¹"),
                "{usual}"
            );
            set_style(Style {
                decimal: Decimal::Comma,
                figures: Figures::at_most(2).unwrap(),
                ..Style::default()
            });
            assert!(examples().contains("2,4\u{a0}±"), "{}", examples());
        });
    }
}
