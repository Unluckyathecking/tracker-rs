//! Reading a length the way people type it.

use std::ops::RangeInclusive;
use tracker_core::notation::typed;

/// Lengths that a project can be saved with, in whatever unit it has.
const SAVED: RangeInclusive<f64> = 1e-18..=1e18;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unit {
    #[default]
    Metres,
    Centimetres,
    Millimetres,
}

impl Unit {
    pub const ALL: [Self; 3] = [Self::Metres, Self::Centimetres, Self::Millimetres];

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Metres => "m",
            Self::Centimetres => "cm",
            Self::Millimetres => "mm",
        }
    }

    pub fn from_symbol(symbol: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|u| u.symbol() == symbol)
    }

    /// The one after a number, whether or not the number can be read.
    pub fn typed(text: &str) -> Option<Self> {
        let unit = text[without_unit(text).len()..].trim().to_lowercase();
        Some(match unit.as_str() {
            "m" | "metre" | "metres" | "meter" | "meters" => Self::Metres,
            "cm" | "cms" | "centimetre" | "centimetres" | "centimeter" | "centimeters" => {
                Self::Centimetres
            }
            "mm" | "mms" | "millimetre" | "millimetres" | "millimeter" | "millimeters" => {
                Self::Millimetres
            }
            _ => return None,
        })
    }

    /// How many places the point moves to turn metres into this.
    fn places(self) -> i32 {
        match self {
            Self::Metres => 0,
            Self::Centimetres => 2,
            Self::Millimetres => 3,
        }
    }

    /// A typed length and its unit, or what to type instead. A unit typed after the
    /// number wins over this one.
    pub fn read(self, text: &str) -> Result<(f64, Self), String> {
        let text = text.trim();
        let digits = without_unit(text);
        let unit = if digits == text {
            self
        } else {
            Self::typed(text).ok_or(EXAMPLE)?
        };
        let digits = &*typed(digits)?;
        if is_ambiguous(digits) {
            let (without, point) = (digits.replace(',', ""), digits.replace(',', "."));
            return Err(format!(
                "{digits} could mean {without} or {point}. Type the one you mean."
            ));
        }
        let value: f64 = digits.replace(',', ".").parse().map_err(|_| EXAMPLE)?;
        if SAVED.contains(&value) {
            Ok((value, unit))
        } else {
            Err(EXAMPLE.into())
        }
    }

    /// The same length in another unit, if that can be saved.
    pub fn turn(self, length: f64, into: Self) -> Option<f64> {
        // Dividing would make 8.2 cm 0.08199999999999999 m.
        let turned = format!("{length}e{}", into.places() - self.places());
        turned.parse().ok().filter(|length| SAVED.contains(length))
    }

    /// The same for a place on an axis, which can also be zero or less.
    pub fn turn_any(self, place: f64, into: Self) -> Option<f64> {
        let turned = format!("{place}e{}", into.places() - self.places());
        turned.parse().ok()
    }
}

/// The number in a length as it was typed.
pub fn without_unit(text: &str) -> &str {
    text.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace())
}

const EXAMPLE: &str = "Type a length above zero, such as 30 cm.";

/// Whether the comma could mark thousands or decimals, as in `1,000`.
pub(super) fn is_ambiguous(number: &str) -> bool {
    number.split_once(',').is_some_and(|(whole, rest)| {
        whole != "0" && rest.len() == 3 && rest.chars().all(|c| c.is_ascii_digit())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::project;
    use tracker_core::calibration::Scale;
    use tracker_core::geom::Point;

    #[test]
    fn lengths_are_read_as_people_type_them() {
        use Unit::{Centimetres, Metres, Millimetres};
        for (text, menu, length, unit) in [
            ("1", Metres, 1.0, Metres),
            (" 30 ", Centimetres, 30.0, Centimetres),
            ("30cm", Metres, 30.0, Centimetres),
            ("30 CM", Metres, 30.0, Centimetres),
            ("0,5 m", Millimetres, 0.5, Metres),
            ("297 mm", Metres, 297.0, Millimetres),
            ("0,125", Metres, 0.125, Metres),
            ("1,25", Metres, 1.25, Metres),
            ("1.000", Metres, 1.0, Metres),
            ("1000 mm", Metres, 1000.0, Millimetres),
            ("100 cms", Metres, 100.0, Centimetres),
            ("30 Centimetres", Metres, 30.0, Centimetres),
            ("2 metres", Millimetres, 2.0, Metres),
            ("5 millimeters", Metres, 5.0, Millimetres),
        ] {
            assert_eq!(menu.read(text), Ok((length, unit)), "{text}");
        }
    }

    #[test]
    fn a_length_is_as_long_in_another_unit() {
        use Unit::{Centimetres, Metres, Millimetres};
        for (length, unit, other, into) in [
            (30.0, Centimetres, 0.3, Metres),
            (8.2, Centimetres, 0.082, Metres),
            (57.0, Millimetres, 0.057, Metres),
            (0.297, Metres, 29.7, Centimetres),
            (0.297, Metres, 297.0, Millimetres),
            (2.1, Centimetres, 21.0, Millimetres),
        ] {
            assert_eq!(unit.turn(length, into), Some(other), "{length}");
            assert_eq!(into.turn(other, unit), Some(length), "{other}");
            assert_eq!(unit.turn(length, unit), Some(length));
        }
        assert_eq!(Metres.turn(1e17, Millimetres), None);
        assert_eq!(Millimetres.turn(1e-17, Metres), None);
    }

    #[test]
    fn a_comma_that_could_mean_thousands_is_asked_about() {
        let told = Unit::Metres.read("1,000 mm").unwrap_err();
        assert_eq!(
            told,
            "1,000 could mean 1000 or 1.000. Type the one you mean."
        );
        for text in ["12,345", "1,000,000", "1,000.5", ",500"] {
            assert!(Unit::Metres.read(text).is_err(), "{text}");
        }
    }

    #[test]
    fn every_length_taken_can_be_saved() {
        for unit in Unit::ALL {
            for length in [SAVED.start(), SAVED.end()] {
                let mut project = project();
                project.calibration.scale = Some(Scale::Line {
                    a: Point::new(0.0, 0.0),
                    b: Point::new(50.0, 0.0),
                    length: unit.read(&length.to_string()).unwrap().0,
                });
                assert!(project.to_bytes().is_ok(), "{length} {unit:?}");
            }
        }
    }

    #[test]
    fn nonsense_is_not_a_length() {
        for text in [
            "", "m", "0", "-1", "1 mile", "1.2.3", "nan", "inf", "1e999", "1e19", "1e20 mm",
            "30 ms", "30 s",
        ] {
            assert_eq!(Unit::Metres.read(text), Err(EXAMPLE.into()), "{text}");
        }
    }
}
