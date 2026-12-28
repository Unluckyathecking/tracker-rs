//! Numbers as people type them.

use super::model::{SIZES, check_unit};
use tracker_core::notation::{typed, written};

/// With a comma or a point.
fn number(text: &str) -> Option<Result<f64, String>> {
    let text = match typed(text.trim()) {
        Ok(text) => text.replace('\u{2212}', "-"),
        Err(asks) => return Some(Err(asks)),
    };
    if let Some((whole, rest)) = text.split_once(',')
        && !matches!(whole.trim_start_matches('-'), "" | "0")
        && rest.len() == 3
        && rest.bytes().all(|c| c.is_ascii_digit())
    {
        return Some(Err(format!(
            "{text} could mean {whole}{rest} or {whole}.{rest}. Type the one you mean."
        )));
    }
    // "inf" and "nan" are numbers to the computer only.
    let has_digit = text.contains(|c: char| c.is_ascii_digit());
    let number: f64 = text.replace(',', ".").parse().ok().filter(|_| has_digit)?;
    number.is_finite().then_some(Ok(number))
}

/// Where the number ends and the unit begins, as in "5 N" and "5N".
fn split(text: &str) -> (&str, &str) {
    let text = text.trim();
    let letters = text.char_indices().find(|(at, c)| {
        let rest = &text[at + c.len_utf8()..];
        // The e of 5e3 is part of the number.
        let is_power = matches!(c, 'e' | 'E')
            && rest.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '+'));
        c.is_whitespace() || (c.is_alphabetic() && !is_power)
    });
    text.split_at(letters.map_or(text.len(), |(at, _)| at))
}

/// The size, and the unit if one was typed with it.
pub fn size(text: &str) -> Result<(f64, Option<String>), String> {
    const EXAMPLE: &str = "Type a size above zero, such as 9.8. The direction says which way \
                           it points.";
    let (digits, unit) = split(text);
    let size = number(digits).ok_or_else(|| written(EXAMPLE))??;
    if !SIZES.contains(&size) {
        return Err(written(EXAMPLE));
    }
    let unit = Some(unit.trim()).filter(|unit| !unit.is_empty());
    let unit = unit
        .map(check_unit)
        .transpose()
        .map_err(|_| written(EXAMPLE))?;
    Ok((size, unit))
}

/// What stands after ±, or nothing if there is none. Its unit is that of the size.
pub fn half(text: &str, unit: &str) -> Result<Option<f64>, String> {
    let example = written("Type how far out the size could be, such as 0.2, or leave this empty.");
    if text.trim().is_empty() {
        return Ok(None);
    }
    let (digits, own) = split(text.trim().trim_start_matches('±'));
    if !matches!(own.trim(), "") && own.trim() != unit {
        return Err(format!("Type it in {unit}, as the size is."));
    }
    let half = number(digits).ok_or_else(|| example.clone())??;
    match half {
        0.0 => Ok(None),
        half if half > 0.0 && half <= *SIZES.end() => Ok(Some(half)),
        _ => Err(example),
    }
}

/// In degrees, any way round.
pub fn direction(text: &str) -> Result<f64, String> {
    const EXAMPLE: &str = "Type a direction in degrees, from 0 to 360. 90 is along y.";
    let text = text.trim().trim_end_matches(['°', '.']).trim();
    let words = ["degrees", "degree", "deg"];
    let digits = words.iter().find_map(|word| text.strip_suffix(word));
    let degrees = number(digits.unwrap_or(text)).ok_or(EXAMPLE)??;
    match degrees.abs() <= 360.0 {
        true => Ok(degrees),
        false => Err(EXAMPLE.into()),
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
            assert_eq!(size("1,234 N"), Ok((1.234, Some("N".into()))));
            assert!(size("1.234").unwrap_err().contains("1234 or 1,234"));
            assert!(size("x").unwrap_err().contains("such as 9,8."));
            assert_eq!(half("0,25", "N"), Ok(Some(0.25)));
            assert!(half("one", "N").unwrap_err().contains("in N"));
            assert!(half("?", "N").unwrap_err().contains("such as 0,2,"));
            assert_eq!(direction("22,5°"), Ok(22.5));
        });
    }

    #[test]
    fn numbers_are_read_as_people_type_them() {
        let n = Some("N".to_owned());
        for (text, read) in [
            ("9.8", (9.8, None)),
            (" 9,8 ", (9.8, None)),
            ("0,125", (0.125, None)),
            ("5 N", (5.0, n.clone())),
            ("5N", (5.0, n)),
            ("5e3", (5000.0, None)),
            ("2 kg m s⁻²", (2.0, Some("kg m s⁻²".into()))),
        ] {
            assert_eq!(size(text), Ok(read), "{text}");
        }
        for text in [
            "", "0", "-3", "N", "inf", "nan", "1e99", "5 3", "1.2.3", "5 ± 1",
        ] {
            let why = size(text).expect_err(text);
            assert!(why.ends_with('.'), "{text}: {why}");
        }
        assert!(size("1,000").unwrap_err().contains("1000 or 1.000"));
    }

    #[test]
    fn nothing_and_zero_are_no_uncertainty() {
        assert_eq!(half("", "N"), Ok(None));
        assert_eq!(half("0", "N"), Ok(None));
        assert_eq!(half("± 0.5 N", "N"), Ok(Some(0.5)));
        assert!(half("5 g", "N").unwrap_err().contains("in N"));
        for text in ["-1", "inf", "x", "1e99"] {
            assert!(half(text, "N").is_err(), "{text}");
        }
    }

    #[test]
    fn directions_go_either_way_round() {
        for (text, read) in [
            ("270", 270.0),
            ("-90", -90.0),
            ("\u{2212}90°", -90.0),
            ("30 deg", 30.0),
            ("22,5", 22.5),
        ] {
            assert_eq!(direction(text), Ok(read), "{text}");
        }
        for text in ["", "up", "400", "nan"] {
            assert!(direction(text).is_err(), "{text}");
        }
    }
}
