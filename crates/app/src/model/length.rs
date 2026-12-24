//! Reading a length the way people type it.

use std::ops::RangeInclusive;

/// Lengths that a project can be saved with, in metres.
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

    /// How many places the point moves to give metres.
    fn places(self) -> u32 {
        match self {
            Self::Metres => 0,
            Self::Centimetres => 2,
            Self::Millimetres => 3,
        }
    }

    /// Metres in a typed length, or what to type instead. A unit typed after the
    /// number wins over this one.
    pub fn metres(self, text: &str) -> Result<f64, String> {
        let text = text.trim();
        let digits = text.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
        let unit = match text[digits.len()..].trim() {
            "" => self,
            typed => Self::from_symbol(&typed.to_lowercase()).ok_or(EXAMPLE)?,
        };
        if is_ambiguous(digits) {
            let (without, point) = (digits.replace(',', ""), digits.replace(',', "."));
            return Err(format!(
                "{digits} could mean {without} or {point}. Type the one you mean."
            ));
        }
        let value: f64 = digits.replace(',', ".").parse().map_err(|_| EXAMPLE)?;
        // Dividing would make 8.2 cm 0.08199999999999999 m.
        let metres = format!("{value}e-{}", unit.places());
        let metres: f64 = metres.parse().map_err(|_| EXAMPLE)?;
        if SAVED.contains(&metres) {
            Ok(metres)
        } else {
            Err(EXAMPLE.into())
        }
    }
}

const EXAMPLE: &str = "Type a length above zero, such as 30 cm.";

/// Whether the comma could mark thousands or decimals, as in `1,000`.
fn is_ambiguous(number: &str) -> bool {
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
        for (text, unit, metres) in [
            ("1", Unit::Metres, 1.0),
            (" 30 ", Unit::Centimetres, 0.3),
            ("30cm", Unit::Metres, 0.3),
            ("30 CM", Unit::Metres, 0.3),
            ("0,5 m", Unit::Millimetres, 0.5),
            ("297 mm", Unit::Metres, 0.297),
            ("0,125", Unit::Metres, 0.125),
            ("1,25", Unit::Metres, 1.25),
            ("1.000", Unit::Metres, 1.0),
            ("1000 mm", Unit::Metres, 1.0),
            ("8.2", Unit::Centimetres, 0.082),
            ("57 mm", Unit::Metres, 0.057),
        ] {
            assert_eq!(unit.metres(text), Ok(metres), "{text}");
        }
    }

    #[test]
    fn a_comma_that_could_mean_thousands_is_asked_about() {
        let told = Unit::Metres.metres("1,000 mm").unwrap_err();
        assert_eq!(
            told,
            "1,000 could mean 1000 or 1.000. Type the one you mean."
        );
        for text in ["12,345", "1,000,000", "1,000.5", ",500"] {
            assert!(Unit::Metres.metres(text).is_err(), "{text}");
        }
    }

    #[test]
    fn every_length_taken_can_be_saved() {
        for metres in [SAVED.start(), SAVED.end()] {
            let mut project = project();
            project.calibration.scale = Some(Scale::Line {
                a: Point::new(0.0, 0.0),
                b: Point::new(50.0, 0.0),
                length: Unit::Metres.metres(&metres.to_string()).unwrap(),
            });
            assert!(project.to_bytes().is_ok(), "{metres}");
        }
    }

    #[test]
    fn nonsense_is_not_a_length() {
        for text in [
            "", "m", "0", "-1", "1 mile", "1.2.3", "nan", "inf", "1e999", "1e19",
        ] {
            assert_eq!(Unit::Metres.metres(text), Err(EXAMPLE.into()), "{text}");
        }
    }
}
