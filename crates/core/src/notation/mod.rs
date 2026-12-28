//! How numbers and their units are written and read: one place for all of it.
//!
//! What is worked out stays in seconds, kilograms, radians and the project's unit of length.
//! The units here are only for showing and typing, so no result depends on them. Without a
//! choice everything is written as if this module did nothing.
//!
//! What a tool needs:
//!
//! - [`Value::told`](crate::table::Value::told) writes a value with its ± and its unit.
//! - [`Value::told_up`](crate::table::Value::told_up) writes a limit or a ± that stands alone,
//!   and [`Value::told_as_typed`](crate::table::Value::told_as_typed) what somebody typed.
//! - [`seconds`] writes a moment, such as `2.35 s`.
//! - [`written`] gives any other number the decimal sign that was chosen.
//! - [`typed`] makes what was typed ready for a parser that wants a point, and [`number`]
//!   reads a number without a unit.
//! - [`Units::turn`] turns numbers for an axis or a column.
//!
//! The choice in force belongs to the thread, as words are made in many places that nobody
//! can hand it to, such as the messages of errors. Whoever starts a thread that writes
//! passes it on with [`within`].

mod style;
mod typed;
mod unit;
mod units;

pub use style::{Decimal, Figures, Powers, Style};
pub use typed::{number, typed};
pub use unit::unit_text;
pub use units::{Angle, Mass, Time, Turn, Units};

pub(crate) use unit::superscript;

use std::cell::Cell;

/// Everything that can be chosen about numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Notation {
    /// Kept with the project, as they change what the numbers in its files say.
    pub units: Units,
    /// Kept with the program, as it is the taste of the person.
    pub style: Style,
}

thread_local! {
    static NOW: Cell<Notation> = const { Cell::new(Notation { units: Units::NONE, style: Style::USUAL }) };
}

/// The choice in force on this thread.
pub fn now() -> Notation {
    NOW.get()
}

pub fn set(notation: Notation) {
    NOW.set(notation);
}

pub fn set_units(units: Units) {
    set(Notation { units, ..now() });
}

pub fn set_style(style: Style) {
    set(Notation { style, ..now() });
}

/// Do something with another choice, and go back to the one before even if it fails.
pub fn within<T>(notation: Notation, work: impl FnOnce() -> T) -> T {
    struct Back(Notation);
    impl Drop for Back {
        fn drop(&mut self) {
            set(self.0);
        }
    }
    let _back = Back(now());
    set(notation);
    work()
}

/// Numbers in a text that has a decimal point, with the sign that was chosen. Only a point
/// between two digits counts, so the end of a sentence stays.
pub fn written(text: &str) -> String {
    if now().style.decimal == Decimal::Point {
        return text.to_owned();
    }
    let mut last = ' ';
    let mut letters = text.chars().peekable();
    let mut done = String::with_capacity(text.len());
    while let Some(letter) = letters.next() {
        let is_inside = last.is_ascii_digit() && letters.peek().is_some_and(char::is_ascii_digit);
        done.push(match letter {
            '.' if is_inside => ',',
            letter => letter,
        });
        last = letter;
    }
    done
}

/// A time in the unit that was chosen, such as `2.35 s`. In another unit it has as many
/// decimals as tell the same moments apart.
pub fn seconds(time: f64, places: usize) -> String {
    let time_unit = now().units.time;
    let places = match time_unit {
        Time::Seconds => places,
        Time::Milliseconds => places.saturating_sub(3),
        Time::Minutes => places + 2,
    };
    let turn = now().units.turn("s");
    let time = turn.value(time);
    written(&format!("{time:.places$} {}", turn.unit))
}

/// How many places the point moves to turn a mass that was typed without a unit into
/// kilograms.
pub fn typed_mass_places() -> i32 {
    match now().units.mass {
        Some(Mass::Grams) => -3,
        _ => 0,
    }
}

/// What to say beside a field for an equation, if other choices could mislead there. What an
/// equation means never changes, so its letters keep the units that everything is worked out
/// in.
pub fn in_equations() -> Option<String> {
    let Notation { units, style } = now();
    let mut said = Vec::new();
    if units != Units::default() {
        said.push(
            "In an equation times are always in s and masses in kg, whatever you chose to see. \
             sin, cos and tan take radians.",
        );
    }
    if style.decimal == Decimal::Comma {
        said.push(
            "In an equation type a point for decimals, as in 1.5. A comma is for lists there.",
        );
    }
    (!said.is_empty()).then(|| said.join(" "))
}

/// An angle in degrees, written with these decimals in the unit that was chosen: `12°`.
pub fn degrees(angle: f64, places: usize) -> String {
    let turn = now().units.turn("°");
    let angle = turn.value(angle);
    if turn.unit == "°" {
        written(&format!("{angle:.places$}°"))
    } else {
        // A radian is large.
        let places = places + 2;
        written(&format!("{angle:.places$} {}", turn.unit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(units: Units, style: Style) -> Notation {
        Notation { units, style }
    }

    #[test]
    fn without_a_choice_nothing_is_changed() {
        for text in ["9.81", "The end. 1.5 s", "1,5", "v2.0.1"] {
            assert_eq!(written(text), text);
        }
        assert_eq!(seconds(2.346, 2), "2.35 s");
        assert_eq!(seconds(-0.5, 3), "-0.500 s");
        assert_eq!(degrees(12.4, 0), "12°");
    }

    #[test]
    fn a_comma_goes_only_into_numbers() {
        let style = Style {
            decimal: Decimal::Comma,
            ..Style::default()
        };
        within(with(Units::default(), style), || {
            assert_eq!(
                written("From 1.5 s to 2.25 s. End."),
                "From 1,5 s to 2,25 s. End."
            );
            assert_eq!(seconds(2.346, 2), "2,35 s");
        });
        assert_eq!(written("1.5"), "1.5");
    }

    #[test]
    fn moments_have_the_unit_that_was_chosen() {
        let of = |time| Units {
            time,
            ..Units::default()
        };
        within(with(of(Time::Milliseconds), Style::default()), || {
            assert_eq!(seconds(2.346, 2), "2346 ms");
            assert_eq!(seconds(0.0123456, 5), "12.35 ms");
        });
        within(with(of(Time::Minutes), Style::default()), || {
            assert_eq!(seconds(90.0, 2), "1.5000 min");
        });
    }

    #[test]
    fn the_choice_before_comes_back_even_after_a_failure() {
        let units = Units {
            time: Time::Minutes,
            ..Units::default()
        };
        let failed = std::panic::catch_unwind(|| {
            within(with(units, Style::default()), || panic!("on purpose"));
        });
        assert!(failed.is_err());
        assert_eq!(now(), Notation::default());
    }
}
