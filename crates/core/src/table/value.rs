//! A number with how far it might be out, and how to write it down.

use super::unit::superscript;
use crate::geom::Measured;

/// Always a real number: `Value::new` turns anything else into a missing value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    value: f64,
    half: Option<f64>,
    at_least: bool,
}

/// What separates whole numbers from tenths. Much of Europe writes `9,81`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Decimal {
    #[default]
    Point,
    Comma,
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

impl Value {
    /// `half` is half the width of a 95 % interval. One that is unknown, zero or
    /// not a number is no uncertainty at all.
    pub fn new(value: f64, half: Option<f64>) -> Option<Self> {
        value.is_finite().then_some(Self {
            value,
            half: half.filter(|h| h.is_finite() && *h > 0.0),
            at_least: false,
        })
    }

    pub fn measured(m: Measured) -> Option<Self> {
        Self::new(m.value, Some(1.96 * m.sigma))
    }

    /// The same number, if its uncertainty is known to be too small. It is then written in
    /// words, never after a ±.
    pub fn at_least(self) -> Self {
        Self {
            at_least: true,
            ..self
        }
    }

    /// Whether [`Value::half`] is only a lower limit. Where it stands by itself, say so
    /// in its heading.
    pub fn is_at_least(self) -> bool {
        self.at_least && self.half.is_some()
    }

    pub fn value(self) -> f64 {
        self.value
    }

    /// Half the width of the 95 % interval, if known.
    pub fn half(self) -> Option<f64> {
        self.half
    }

    /// Power of ten of the last digit worth showing. The uncertainty keeps two
    /// figures, and the value stops at the same place. `None` without one.
    pub fn last_place(self) -> Option<i32> {
        self.half.map(|half| {
            let last = exponent(half) - 1;
            // 0.0996 becomes 0.10, not 0.100.
            last + i32::from(scaled(half, -last).round() >= 100.0)
        })
    }

    /// For reading: `1.234 ± 0.012`, or `(6.67430 ± 0.00015) × 10⁻¹¹`. Without an
    /// uncertainty, up to six figures.
    pub fn rounded(self, decimal: Decimal) -> String {
        self.with_unit(decimal, "")
    }

    /// As [`Value::rounded`], with a unit: `1.406 ± 0.012 s`. A lower limit has the same
    /// digits: `1.406 s, uncertainty at least 0.012 s`.
    pub fn with_unit(self, decimal: Decimal, unit: &str) -> String {
        let unit = match unit.trim() {
            "" => String::new(),
            unit => format!(" {unit}"),
        };
        // Beyond sixteen figures there are no more digits to show.
        let shown = self.half.zip(self.last_place());
        let Some((half, last)) = shown.filter(|(_, last)| scaled(self.value, -last).abs() < 1e16)
        else {
            return decimal.write(&plain(self.value)) + &unit;
        };
        let (value, half, power) = digits(self.value, half, last);
        let (value, half) = (decimal.write(&value), decimal.write(&half));
        if self.at_least {
            format!("{value}{power}{unit}, uncertainty at least {half}{power}{unit}")
        } else if power.is_empty() {
            format!("{value} ± {half}{unit}")
        } else {
            format!("({value} ± {half}){power}{unit}")
        }
    }
}

/// Power of ten of the first digit. Sixteen figures are written so that a
/// rounding error in the last place does not turn 10 into 9.999.
fn exponent(value: f64) -> i32 {
    let text = format!("{value:.15e}");
    text.rsplit_once('e')
        .and_then(|(_, power)| power.parse().ok())
        .unwrap_or(0)
}

/// Plain digits are easy to read for sizes from a thousandth to a million.
fn needs_power(exponent: i32) -> bool {
    !(-3..6).contains(&exponent)
}

/// A value and its uncertainty to the same place, and the power of ten that both need.
fn digits(value: f64, half: f64, last: i32) -> (String, String, String) {
    // Whole numbers of the last place. Adding zero turns -0 into 0.
    let value = scaled(value, -last).round() + 0.0;
    let half = scaled(half, -last).round();
    let first = last + exponent(value).max(1);
    let (places, step, power) = if needs_power(first) {
        ((first - last) as usize, last - first, Some(first))
    } else {
        ((-last).max(0) as usize, last, None)
    };
    let (value, half) = (scaled(value, step), scaled(half, step));
    let power = power.map_or(String::new(), |power| {
        format!(" × 10{}", superscript(power))
    });
    (
        format!("{value:.places$}"),
        format!("{half:.places$}"),
        power,
    )
}

/// `value` times a power of ten, in two steps so that neither step overflows.
pub(crate) fn scaled(value: f64, power: i32) -> f64 {
    let half = power / 2;
    value * 10f64.powi(half) * 10f64.powi(power - half)
}

fn plain(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        // Adding zero turns -0 into 0.
        return format!("{}", value + 0.0);
    }
    let text = format!("{value:.5e}");
    let Some((digits, power)) = text.rsplit_once('e') else {
        return text;
    };
    let power: i32 = power.parse().unwrap_or(0);
    if needs_power(power) {
        let digits = digits.trim_end_matches('0').trim_end_matches('.');
        return format!("{digits} × 10{}", superscript(power));
    }
    text.parse::<f64>().map_or(text, |short| format!("{short}"))
}
