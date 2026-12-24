//! Reading a length the way people type it.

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

    fn in_a_metre(self) -> f64 {
        match self {
            Self::Metres => 1.0,
            Self::Centimetres => 100.0,
            Self::Millimetres => 1000.0,
        }
    }

    /// Metres in a typed length. A unit typed after the number wins over this one.
    pub fn metres(self, text: &str) -> Option<f64> {
        let text = text.trim();
        let digits = text.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
        let unit = match text[digits.len()..].trim() {
            "" => self,
            typed => Self::from_symbol(&typed.to_lowercase())?,
        };
        let value: f64 = digits.replace(',', ".").parse().ok()?;
        let metres = value / unit.in_a_metre();
        (metres.is_finite() && metres > 0.0).then_some(metres)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_read_as_people_type_them() {
        for (text, unit, metres) in [
            ("1", Unit::Metres, 1.0),
            (" 30 ", Unit::Centimetres, 0.3),
            ("30cm", Unit::Metres, 0.3),
            ("30 CM", Unit::Metres, 0.3),
            ("0,5 m", Unit::Millimetres, 0.5),
            ("297 mm", Unit::Metres, 0.297),
        ] {
            assert_eq!(unit.metres(text), Some(metres), "{text}");
        }
    }

    #[test]
    fn nonsense_is_not_a_length() {
        for text in ["", "m", "0", "-1", "1 mile", "1.2.3", "nan", "inf", "1e999"] {
            assert_eq!(Unit::Metres.metres(text), None, "{text}");
        }
    }
}
