//! Reading a mass the way people type it.

use std::ops::RangeInclusive;
use tracker_core::geom::Measured;
use tracker_core::notation::{self, typed, written};

/// Masses that make sense for something filmed, in kilograms.
pub const SENSIBLE: RangeInclusive<f64> = 1e-9..=1e9;

/// How many standard uncertainties a ± stands for, here as everywhere in the window.
const HALF: f64 = 1.96;

const EXAMPLE: &str = "Type a mass above zero with its unit, such as 200 g or 0.2 kg.";

/// A mass in kilograms, or what to type instead. `200 g ± 1 g` and `200 ± 1 g` also say
/// how sure it is. Without that it is taken as exact.
pub fn read_mass(text: &str) -> Result<Measured, String> {
    let text = text.replace("+/-", "±").replace("+-", "±");
    let (mass, half) = match text.split_once('±') {
        Some((mass, half)) => (mass, Some(half)),
        None => (text.as_str(), None),
    };
    let (mass, own) = split(mass)?;
    let (half, unit) = half.map_or(Ok(("0", None)), split)?;
    let places = own.or(unit).ok_or_else(|| written(EXAMPLE))?;
    let value = kilograms(mass, places)?;
    let half = kilograms(half, unit.unwrap_or(places))?;
    if !SENSIBLE.contains(&value) {
        return Err(written(EXAMPLE));
    }
    if !(0.0..value).contains(&half) {
        return Err("The uncertainty has to be smaller than the mass.".into());
    }
    Ok(Measured::new(value, half / HALF))
}

/// A mass as it would be typed.
pub fn write_mass(mass: Measured) -> String {
    let is_small = match notation::now().units.mass {
        Some(unit) => unit == notation::Mass::Grams,
        None => mass.value < 1.0,
    };
    let (unit, places) = if is_small { ("g", 3) } else { ("kg", 0) };
    // Turning it into standard uncertainties and back must not add any digits.
    let half = move_point(&format!("{:.2e}", HALF * mass.sigma), 0);
    let shown = |kilograms: f64| move_point(&kilograms.to_string(), places).unwrap_or(kilograms);
    let value = shown(mass.value);
    written(&match half.filter(|half| *half > 0.0) {
        Some(half) => format!("{value} ± {} {unit}", shown(half)),
        None => format!("{value} {unit}"),
    })
}

/// The number, and how many places the point moves to turn it into kilograms, if there
/// is a unit.
fn split(text: &str) -> Result<(&str, Option<i32>), String> {
    let text = text.trim();
    let digits = text.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
    let places = match &text[digits.len()..].trim().to_lowercase()[..] {
        "" => None,
        "kg" => Some(0),
        "g" => Some(-3),
        "mg" => Some(-6),
        _ => return Err(written(EXAMPLE)),
    };
    Ok((digits, places))
}

/// A number with a point or a comma in it.
fn number(digits: &str) -> Result<f64, String> {
    let digits = &*typed(digits.trim())?;
    // The comma in `1,000` could mark thousands or decimals.
    let is_ambiguous = digits.split_once(',').is_some_and(|(whole, rest)| {
        whole != "0" && rest.len() == 3 && rest.chars().all(|c| c.is_ascii_digit())
    });
    if is_ambiguous {
        let (without, point) = (digits.replace(',', ""), digits.replace(',', "."));
        return Err(format!(
            "{digits} could mean {without} or {point}. Type the one you mean."
        ));
    }
    let value = digits.replace(',', ".").parse();
    value.map_err(|_| written(EXAMPLE))
}

fn kilograms(digits: &str, places: i32) -> Result<f64, String> {
    let value = number(digits)?;
    let value = move_point(&value.to_string(), places);
    value.ok_or_else(|| written(EXAMPLE))
}

/// Dividing by 1000 would leave digits that nobody typed.
fn move_point(number: &str, places: i32) -> Option<f64> {
    let (digits, power) = number.split_once('e').unwrap_or((number, "0"));
    let power = power.parse::<i32>().ok()?.checked_add(places)?;
    let moved: f64 = format!("{digits}e{power}").parse().ok()?;
    moved.is_finite().then_some(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masses_are_read_as_people_type_them() {
        for (text, mass, half) in [
            ("200 g", 0.2, 0.0),
            ("200g", 0.2, 0.0),
            (" 0.2 KG ", 0.2, 0.0),
            ("0,2 kg", 0.2, 0.0),
            ("500 mg", 0.0005, 0.0),
            ("200 g ± 1 g", 0.2, 0.001),
            ("200 ± 1 g", 0.2, 0.001),
            ("200 g +/- 1", 0.2, 0.001),
            ("0.2 kg +- 5 g", 0.2, 0.005),
        ] {
            let read = read_mass(text).unwrap();
            assert_eq!(read.value, mass, "{text}");
            assert!((1.96 * read.sigma - half).abs() < 1e-12, "{text}");
        }
    }

    #[test]
    fn what_could_mean_two_things_or_nothing_is_not_guessed() {
        for text in [
            "",
            "g",
            "200",
            "200 ± 1",
            "0 g",
            "-5 g",
            "200 lb",
            "nan g",
            "inf kg",
            "1e400 kg",
            "200 g ± x",
            "200 g ± 1 cm",
            "1 ± 2 ± 3 g",
        ] {
            assert_eq!(read_mass(text).unwrap_err(), EXAMPLE, "{text}");
        }
        assert!(read_mass("1,000 g").unwrap_err().contains("1000 or 1.000"));
        for text in ["200 g ± 200 g", "200 g ± -1 g", "0.2 g ± 1 kg"] {
            let why = read_mass(text).unwrap_err();
            assert!(why.contains("smaller than the mass"), "{text}");
        }
    }

    #[test]
    fn a_mass_is_written_as_it_was_typed() {
        for text in [
            "200 g",
            "200 ± 1 g",
            "1.25 ± 0.05 kg",
            "4.7 g",
            "0.5 ± 0.013 g",
        ] {
            assert_eq!(write_mass(read_mass(text).unwrap()), text);
        }
    }
}
