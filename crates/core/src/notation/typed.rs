//! Reading numbers the way people type them.

use super::{Decimal, now};
use std::borrow::Cow;

/// A typed number as every parser here takes it, or a question if it could mean two things.
///
/// Without a choice nothing is changed: each parser takes a comma for a point too, and asks
/// about `1,000`. For those who chose the comma it is the other way round: `1,234` is a bit
/// more than one, and `1.234` is asked about.
pub fn typed(number: &str) -> Result<Cow<'_, str>, String> {
    if now().style.decimal == Decimal::Point {
        return Ok(number.into());
    }
    let text = number.trim();
    if let Some((whole, rest)) = text.split_once('.') {
        let is_whole = !whole.trim_start_matches(['-', '−', '+', '0']).is_empty();
        if is_whole && rest.len() == 3 && rest.bytes().all(|c| c.is_ascii_digit()) {
            return Err(format!(
                "{text} could mean {whole}{rest} or {whole},{rest}. Type the one you mean."
            ));
        }
    }
    Ok(number.replace(',', ".").into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notation::{Notation, Style, within};

    #[test]
    fn without_a_choice_the_text_stays_as_it_is() {
        for text in ["1,000", "1.000", " 9,81 ", "x", ""] {
            assert_eq!(typed(text), Ok(text.into()));
        }
    }

    #[test]
    fn with_the_comma_chosen_it_is_the_point_that_is_asked_about() {
        let notation = Notation {
            style: Style::with(Decimal::Comma),
            ..Notation::default()
        };
        within(notation, || {
            for (text, read) in [
                ("1,234", "1.234"),
                ("9,81", "9.81"),
                ("9.81", "9.81"),
                ("0.125", "0.125"),
                ("−0.125", "−0.125"),
                ("12", "12"),
                // Which no parser takes.
                ("1.234,5", "1.234.5"),
            ] {
                assert_eq!(typed(text), Ok(read.into()));
            }
            let asked = "1.234 could mean 1234 or 1,234. Type the one you mean.";
            assert_eq!(typed(" 1.234 "), Err(asked.into()));
            assert!(typed("-12.500").is_err());
        });
    }
}
