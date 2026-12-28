//! Reading a number the way people type it, with its unit or without.

use super::length::{is_ambiguous, without_unit};
use tracker_core::notation::{typed, written};

/// Larger ones are nothing that was filmed, and would overflow when squared.
const LARGEST: f64 = 1e18;

/// A typed number, or what to type instead. `what` begins the sentence, as in "x". Only
/// `unit` may stand after the number.
pub fn read_number(text: &str, what: &str, unit: &str) -> Result<f64, String> {
    // Copied text has a longer minus than the keyboard has.
    let text = text.trim().replace('−', "-");
    let example = || written(&format!("{what} has to be a number, such as 0.25."));
    if text.is_empty() {
        return Err(example());
    }
    let bare = text.strip_suffix(unit).unwrap_or(&text).trim_end();
    let digits = without_unit(bare);
    if !digits.contains(|c: char| c.is_ascii_digit()) {
        return Err(example());
    }
    if digits != bare {
        return Err(format!("{what} has to be in {unit}, as the axes are."));
    }
    let digits = &*typed(digits)?;
    if is_ambiguous(digits.trim_start_matches(['-', '+'])) {
        let (without, point) = (digits.replace(',', ""), digits.replace(',', "."));
        return Err(format!(
            "{digits} could mean {without} or {point}. Type the one you mean."
        ));
    }
    let number: f64 = digits.replace(',', ".").parse().map_err(|_| example())?;
    if number.abs() <= LARGEST {
        Ok(number)
    } else {
        Err(format!("{what} is too large."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::notation::{Decimal, Notation, Style, within};

    #[test]
    fn with_the_comma_chosen_it_is_the_point_that_is_asked_about() {
        let notation = Notation {
            style: Style::with(Decimal::Comma),
            ..Notation::default()
        };
        within(notation, || {
            assert_eq!(read_number("−1,234 m", "x", "m"), Ok(-1.234));
            let why = read_number("1.234", "x", "m").unwrap_err();
            assert!(why.contains("1234 or 1,234"), "{why}");
            assert!(read_number("", "x", "m").unwrap_err().contains("0,25"));
        });
    }

    #[test]
    fn numbers_are_read_as_people_type_them() {
        for (text, number) in [
            ("0.25", 0.25),
            (" -3 ", -3.0),
            ("−1,5", -1.5),
            ("+2", 2.0),
            (".5", 0.5),
            ("0,125", 0.125),
            ("-0,125", -0.125),
            ("1e-3", 1e-3),
            ("12 m", 12.0),
            ("12m", 12.0),
        ] {
            assert_eq!(read_number(text, "x", "m"), Ok(number), "{text}");
        }
    }

    #[test]
    fn what_cannot_be_read_is_refused_in_words() {
        for (text, told) in [
            ("", "such as 0.25"),
            ("  ", "such as 0.25"),
            ("m", "such as 0.25"),
            ("left", "such as 0.25"),
            ("NaN", "such as 0.25"),
            ("inf", "such as 0.25"),
            ("-inf", "a number"),
            ("1.2.3", "such as 0.25"),
            ("=1+1", "such as 0.25"),
            ("3 cm", "in m"),
            ("1,000", "Type the one you mean"),
            ("-1,000", "Type the one you mean"),
            ("1e999", "too large"),
            ("1e19", "too large"),
        ] {
            let why = read_number(text, "x", "m").unwrap_err();
            assert!(why.contains(told), "{text}: {why}");
        }
    }
}
