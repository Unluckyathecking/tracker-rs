//! A mass as it is typed.

use serde::{Deserialize, Serialize};
use tracker_core::geom::Measured;
use tracker_core::notation::{typed, typed_mass_places, written};

/// What stands after ± for one standard uncertainty, as everywhere in the window.
pub const HALF: f64 = 1.96;

/// In kilograms, from a speck of dust to a mountain.
const MASSES: std::ops::RangeInclusive<f64> = 1e-12..=1e12;

/// What one object has.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mass {
    /// The number of the object, which stays its own when others are removed.
    pub object: u32,
    pub kilograms: f64,
    /// What stands after ±, or 0 if nothing was typed.
    pub half: f64,
}

impl Mass {
    pub fn known(object: u32, kilograms: Measured) -> Self {
        Self {
            object,
            kilograms: kilograms.value,
            half: HALF * kilograms.sigma,
        }
    }

    pub fn makes_sense(&self) -> bool {
        MASSES.contains(&self.kilograms) && (0.0..self.kilograms).contains(&self.half)
    }

    pub fn measured(&self) -> Measured {
        Measured::new(self.kilograms, self.half / HALF)
    }
}

/// A number as people type it, with a comma or a point.
fn number(text: &str) -> Option<Result<f64, String>> {
    let text = &*match typed(text) {
        Ok(text) => text,
        Err(asks) => return Some(Err(asks)),
    };
    if let Some((whole, rest)) = text.split_once(',')
        && !whole.trim_start_matches('0').is_empty()
        && rest.len() == 3
        && rest.bytes().all(|c| c.is_ascii_digit())
    {
        return Some(Err(format!(
            "{text} could mean {whole}{rest} or {whole}.{rest}. Type the one you mean."
        )));
    }
    let number: f64 = text.replace(',', ".").parse().ok()?;
    number.is_finite().then_some(Ok(number))
}

/// In kilograms, or nothing if nothing was typed. A number without a unit is in the one
/// that was chosen for masses.
pub fn read(text: &str) -> Result<Option<f64>, String> {
    const EXAMPLE: &str = "Type a mass above zero, such as 0.058 kg or 58 g.";
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let digits = text.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
    let places = match text[digits.len()..].trim().to_lowercase().as_str() {
        "" => typed_mass_places(),
        "kg" | "kgs" | "kilogram" | "kilograms" => 0,
        "g" | "gram" | "grams" => -3,
        "mg" | "milligram" | "milligrams" => -6,
        _ => return Err(written(EXAMPLE)),
    };
    let number = number(digits).ok_or_else(|| written(EXAMPLE))??;
    // Dividing would make 8.2 g 0.008199999999999999 kg.
    let kilograms: f64 = format!("{number}e{places}")
        .parse()
        .map_err(|_| written(EXAMPLE))?;
    if MASSES.contains(&kilograms) {
        Ok(Some(kilograms))
    } else {
        Err(written(EXAMPLE))
    }
}

/// What stands after ±, in kilograms.
pub fn read_half(text: &str) -> Result<f64, String> {
    const EXAMPLE: &str = "Type how far out the mass could be, such as 0.001 kg or 1 g.";
    match text.trim() {
        "0" => Ok(0.0),
        text => Ok(read(text).map_err(|_| written(EXAMPLE))?.unwrap_or(0.0)),
    }
}
