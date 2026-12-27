//! One cell as a number, once the decimal sign is known.

use crate::table::Decimal;
use std::ops::RangeInclusive;

/// From far below the mass of an electron to far above that of a galaxy. Squares of larger
/// ones could overflow in a fit.
pub const SIZES: RangeInclusive<f64> = 1e-60..=1e60;

/// Signs for minus that spreadsheets and word processors write.
fn is_minus(c: char) -> bool {
    matches!(c, '-' | '−' | '–' | '\u{2010}' | '\u{2011}')
}

/// Spaces that stand inside a number, and never between two.
fn is_thin(c: char) -> bool {
    matches!(c, '\u{a0}' | '\u{2009}' | '\u{202f}')
}

fn signs(decimal: Decimal) -> (char, char) {
    match decimal {
        Decimal::Point => ('.', ','),
        Decimal::Comma => (',', '.'),
    }
}

/// The number, with the other sign between thousands, as in `1,234.5`. None for anything
/// else, with a unit too: `5 cm` among metres would be a hundred times too much.
pub fn number(cell: &str, decimal: Decimal) -> Option<f64> {
    let (sign, thousands) = signs(decimal);
    let cell = cell.trim();
    let mut rest = cell.chars();
    let (minus, body) = match rest.next()? {
        c if is_minus(c) => ("-", rest.as_str()),
        '+' => ("", rest.as_str()),
        _ => ("", cell),
    };
    let (digits, power) = match body.split_once(['e', 'E']) {
        Some((digits, power)) => (digits, power.replace(is_minus, "-")),
        None => (body, "0".into()),
    };
    let (whole, part) = match digits.split_once(sign) {
        Some((whole, part)) => (whole, part),
        None => (digits, ""),
    };
    let whole = grouped(whole, thousands)?;
    let is_digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    let power_digits = power.strip_prefix(['-', '+']).unwrap_or(&power);
    let is_right = is_digits(&whole)
        && is_digits(part)
        && !(whole.is_empty() && part.is_empty())
        && !power_digits.is_empty()
        && is_digits(power_digits);
    if !is_right {
        return None;
    }
    format!("{minus}{whole}.{part}0e{power}").parse().ok()
}

/// The digits without what stands between thousands. None if that is not where it should be.
fn grouped(whole: &str, thousands: char) -> Option<String> {
    let is_between = |c: char| c == thousands || is_thin(c);
    if !whole.contains(is_between) {
        return Some(whole.into());
    }
    let groups: Vec<&str> = whole.split(is_between).collect();
    let (first, others) = groups.split_first()?;
    // Nobody writes 125 as `0,125`.
    let is_right = !first.starts_with('0')
        && (1..=3).contains(&first.len())
        && others.iter().all(|g| g.len() == 3);
    is_right.then(|| groups.concat())
}

/// A number that somebody types by itself, with either decimal sign. None too for one such as
/// `1,234`, which could be meant in two ways.
pub fn typed_number(text: &str) -> Option<f64> {
    let [point, comma] = [Decimal::Point, Decimal::Comma].map(|sign| number(text, sign));
    let is_clear = text.contains('.') || !matches!(hint(text), Hint::Either(_));
    let value = point.or(comma).filter(|_| is_clear)?;
    (value == 0.0 || SIZES.contains(&value.abs())).then_some(value)
}

/// What a cell tells about the decimal sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    /// It is a number with this one only.
    Only(Decimal),
    /// `1,234` is a number either way, and not the same. This would be its decimal sign.
    Either(Decimal),
    /// It has no sign, or is no number.
    None,
}

pub fn hint(cell: &str) -> Hint {
    let [point, comma] = [Decimal::Point, Decimal::Comma].map(|sign| number(cell, sign));
    match (point, comma) {
        (Some(_), None) => Hint::Only(Decimal::Point),
        (None, Some(_)) => Hint::Only(Decimal::Comma),
        (Some(a), Some(b)) if a != b || (a == 0.0 && cell.contains(['.', ','])) => {
            Hint::Either(match cell.contains(',') {
                true => Decimal::Comma,
                false => Decimal::Point,
            })
        }
        _ => Hint::None,
    }
}

/// Whether it has something between its thousands, with this decimal sign.
pub fn has_groups(cell: &str, decimal: Decimal) -> bool {
    cell.contains(signs(decimal).1)
}

/// Whether it can only be read with that sign between its thousands: it has the decimal sign
/// too, or the other one twice.
pub fn shows_groups(cell: &str, decimal: Decimal) -> bool {
    has_groups(cell, decimal) && hint(cell) == Hint::Only(decimal)
}
