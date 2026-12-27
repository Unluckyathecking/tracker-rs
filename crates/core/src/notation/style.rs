//! How the digits of a number are written.

use std::num::NonZeroU8;

/// What separates whole numbers from tenths. Much of Europe writes `9,81`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Decimal {
    #[default]
    Point,
    Comma,
}

/// How many figures a value has at most. The ± always has the last word: a value never has
/// more figures than it allows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Figures {
    /// As many as the ± allows.
    #[default]
    FromSpread,
    AtMost(NonZeroU8),
}

/// When a number is written with a power of ten.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Powers {
    /// For the very large and the very small.
    #[default]
    WhereLong,
    Always,
    /// Only where the number would be too long to read.
    Never,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub decimal: Decimal,
    pub figures: Figures,
    pub powers: Powers,
}

impl Decimal {
    /// Rewrite a number that has a decimal point.
    pub fn write(self, number: &str) -> String {
        match self {
            Self::Point => number.to_owned(),
            Self::Comma => number.replace('.', ","),
        }
    }

    /// Every digit of a number, in a form that spreadsheets read as a number.
    pub fn full(self, number: f64) -> String {
        // Adding zero turns -0 into 0.
        let number = number + 0.0;
        self.write(&if number == 0.0 || (1e-5..1e15).contains(&number.abs()) {
            format!("{number}")
        } else {
            format!("{number:E}")
        })
    }
}

impl Figures {
    /// The choices besides the usual one.
    pub const FEWER: std::ops::RangeInclusive<u8> = 1..=6;

    pub fn at_most(count: u8) -> Option<Self> {
        let count = Some(count).filter(|count| Self::FEWER.contains(count));
        count.and_then(NonZeroU8::new).map(Self::AtMost)
    }
}

impl Powers {
    /// Whether a number whose first digit stands at this power of ten needs one written.
    pub fn is_needed(self, exponent: i32) -> bool {
        match self {
            // Plain digits are easy to read for sizes from a thousandth to a million.
            Self::WhereLong => !(-3..6).contains(&exponent),
            Self::Always => exponent != 0,
            Self::Never => !(-9..12).contains(&exponent),
        }
    }
}

impl Style {
    pub(super) const USUAL: Self = Self {
        decimal: Decimal::Point,
        figures: Figures::FromSpread,
        powers: Powers::WhereLong,
    };

    pub fn with(decimal: Decimal) -> Self {
        Self {
            decimal,
            ..Self::USUAL
        }
    }

    /// A number of its own for each style, and 0 for the usual one.
    pub fn number(self) -> u64 {
        let decimal = u64::from(self.decimal == Decimal::Comma);
        let figures = match self.figures {
            Figures::FromSpread => 0,
            Figures::AtMost(count) => u64::from(count.get()),
        };
        let powers = match self.powers {
            Powers::WhereLong => 0,
            Powers::Always => 1,
            Powers::Never => 2,
        };
        decimal + 2 * (powers + 3 * figures)
    }

    /// For a small file. [`Style::from_words`] reads it again.
    pub fn words(self) -> String {
        let decimal = match self.decimal {
            Decimal::Point => "point",
            Decimal::Comma => "comma",
        };
        let figures = match self.figures {
            Figures::FromSpread => "auto".to_owned(),
            Figures::AtMost(count) => count.to_string(),
        };
        let powers = match self.powers {
            Powers::WhereLong => "auto",
            Powers::Always => "always",
            Powers::Never => "plain",
        };
        format!("decimal {decimal}\nfigures {figures}\npowers {powers}\n")
    }

    /// `None` for anything but what [`Style::words`] writes: half a choice would be nobody's.
    pub fn from_words(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let mut next = |name: &str| lines.next()?.strip_prefix(name)?.strip_prefix(' ');
        let decimal = match next("decimal")? {
            "point" => Decimal::Point,
            "comma" => Decimal::Comma,
            _ => return None,
        };
        let figures = match next("figures")? {
            "auto" => Figures::FromSpread,
            count => Figures::at_most(count.parse().ok()?)?,
        };
        let powers = match next("powers")? {
            "auto" => Powers::WhereLong,
            "always" => Powers::Always,
            "plain" => Powers::Never,
            _ => return None,
        };
        let style = Self {
            decimal,
            figures,
            powers,
        };
        lines.next().is_none().then_some(style)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_style_comes_back_from_its_words() {
        let mut numbers = std::collections::BTreeSet::new();
        assert_eq!(Style::default().number(), 0);
        for decimal in [Decimal::Point, Decimal::Comma] {
            for count in 0..=6 {
                for powers in [Powers::WhereLong, Powers::Always, Powers::Never] {
                    let style = Style {
                        decimal,
                        figures: Figures::at_most(count).unwrap_or_default(),
                        powers,
                    };
                    assert_eq!(Style::from_words(&style.words()), Some(style));
                    assert!(numbers.insert(style.number()));
                }
            }
        }
    }

    #[test]
    fn anything_else_is_no_style() {
        let right = Style::default().words();
        let newer = format!("{right}thousands space\n");
        for text in [
            "",
            "comma",
            "decimal comma",
            "decimal comma\nfigures 9\npowers auto\n",
            "decimal comma\nfigures 0\npowers auto\n",
            "decimal dash\nfigures 2\npowers auto\n",
            &newer,
        ] {
            assert_eq!(Style::from_words(text), None, "{text}");
        }
    }
}
