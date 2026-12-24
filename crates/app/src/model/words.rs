//! Plain words for things the core names briefly.

use tracker_core::analysis::unit;
use tracker_core::fit::{Fit, Model};
use tracker_core::geom::Measured;
use tracker_core::project::Axis;
use tracker_core::table::{Decimal, Value, unit_text};
use tracker_core::track::Miss;

/// `m/s^2` as it is printed, `m s⁻²`.
pub fn tidy_unit(unit: &str) -> String {
    unit_text(unit)
}

/// What to do when tracking stops for this reason.
pub fn advice(why: Miss) -> &'static str {
    match why {
        Miss::Edge => "If it has left the picture, you are finished. If not, click it to carry on.",
        Miss::Tied | Miss::Ambiguous => "Click the right one to carry on.",
        Miss::Unlike => {
            "Click it to carry on. If something is in front of it, first move along to where it shows again."
        }
        Miss::Vague => {
            "Click it if you can make it out. If not, first move along to where it is clearer."
        }
    }
}

pub fn curve_name(model: Model) -> &'static str {
    match model {
        Model::Line => "Straight line",
        Model::Parabola => "Parabola",
        Model::Sine => "Sine wave",
        Model::DampedSine => "Fading sine wave",
        Model::Exponential => "Exponential",
    }
}

/// When to use a curve.
pub fn curve_hint(model: Model) -> &'static str {
    match model {
        Model::Line => "For a steady velocity",
        Model::Parabola => "For a steady acceleration",
        Model::Sine => "For something that swings or bounces on a spring",
        Model::DampedSine => "For a swing that dies away",
        Model::Exponential => "For something that slows towards a limit",
    }
}

fn letter(axis: Axis) -> &'static str {
    match axis {
        Axis::X => "x",
        Axis::Y => "y",
    }
}

pub fn equation(model: Model, axis: Axis) -> String {
    let s = letter(axis);
    match model {
        Model::Line => format!("{s} = {s}0 + v t"),
        Model::Parabola => format!("{s} = {s}0 + v0 t + ½ a t²"),
        Model::Sine => format!("{s} = c + A sin(2π t / T + p)"),
        Model::DampedSine => format!("{s} = c + A exp(−t / τ) sin(2π t / T + p)"),
        Model::Exponential => format!("{s} = c + A exp(−k t)"),
    }
}

/// Words, symbol, and value with its uncertainty and unit, for each number in a
/// fitted curve.
pub fn parameters(fit: &Fit, axis: Axis, length: &str) -> Vec<(&'static str, String, String)> {
    // Zero need not be where the fitted part starts.
    let words: &[&str] = match fit.model {
        Model::Line => &["Position at t = 0:", "Velocity"],
        Model::Parabola => &["Position at t = 0:", "Velocity at t = 0:", "Acceleration"],
        Model::Sine => &["Middle", "Amplitude", "Phase", "Period"],
        Model::DampedSine => &[
            "Middle",
            "Amplitude at t = 0:",
            "Phase",
            "Period",
            "Fading time",
        ],
        Model::Exponential => &["Final position", "Distance to go at t = 0:", "Rate"],
    };
    let names = fit.model.parameters();
    words
        .iter()
        .zip(names)
        .zip(&fit.parameters)
        .map(|((words, (name, lengths, seconds)), value)| {
            let symbol = match *name {
                "x0" => format!("{}0", letter(axis)),
                "tau" => "τ".into(),
                name => name.into(),
            };
            let unit = tidy_unit(&unit(length, *lengths, *seconds));
            (*words, symbol, told_as(*value, &unit, |v| fit.value(v)))
        })
        .collect()
}

/// The number most people fit this curve for, by its place in [`parameters`].
pub fn main_parameter(model: Model) -> usize {
    match model {
        Model::Line => 1,
        Model::Parabola | Model::Exponential => 2,
        Model::Sine | Model::DampedSine => 3,
    }
}

/// Units for lengths too small or large for plain digits, in metres. Nobody films
/// anything that calls for a smaller one.
const LENGTHS: [(&str, f64); 3] = [("km", 1e3), ("m", 1.0), ("mm", 1e-3)];

/// A value with its 95 % interval and unit. A length that would need a power of ten
/// is told in another unit if that helps.
pub fn told(value: Measured, unit: &str) -> String {
    told_as(value, unit, Value::measured)
}

/// As [`told`], for a value whose uncertainty would be too small.
pub fn told_without(value: Measured, unit: &str) -> String {
    told_as(value, unit, |value| {
        Value::measured(value).map(Value::not_known)
    })
}

/// `value_of` knows whether the uncertainty is known.
fn told_as(value: Measured, unit: &str, value_of: impl Fn(Measured) -> Option<Value>) -> String {
    let written = |value, unit: &str| {
        let text = value_of(value).map(|value| value.with_unit(Decimal::Point, unit));
        text.map_or("not known".into(), |text| minus(&text))
    };
    let text = written(value, unit);
    let not_known = value_of(value).is_some_and(Value::is_not_known);
    // Then only the number itself can choose a unit.
    let value = match not_known {
        true => Measured::new(value.value, 0.0),
        false => value,
    };
    if !text.contains('×') {
        return text;
    }
    let other = in_other_unit(value, unit).map(|(value, unit)| written(value, &unit));
    other.filter(|other| !other.contains('×')).unwrap_or(text)
}

/// The largest unit that does not make the number tiny, or else the smallest.
fn in_other_unit(value: Measured, unit: &str) -> Option<(Measured, String)> {
    let (length, rest) = unit.split_at(unit.find(' ').unwrap_or(unit.len()));
    let metres = match length {
        "cm" => 0.01,
        _ => LENGTHS.iter().find(|(name, _)| *name == length)?.1,
    };
    let size = value.value.abs().max(1.96 * value.sigma) * metres;
    let suits = LENGTHS.iter().find(|(_, one)| size >= 0.1 * one);
    let (name, one) = suits.or(LENGTHS.last())?;
    let times = metres / one;
    let value = Measured::new(value.value * times, value.sigma * times);
    Some((value, format!("{name}{rest}")))
}

/// A true minus sign is as wide as a plus and does not look like a dash. The number comes
/// first, and a unit keeps any dash of its own.
fn minus(text: &str) -> String {
    if let Some(rest) = text.strip_prefix('-') {
        format!("−{rest}")
    } else if let Some(rest) = text.strip_prefix("(-") {
        format!("(−{rest}")
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::fit::Doubt;

    #[test]
    fn a_fit_is_told_in_words_with_units() {
        let fit = Fit {
            model: Model::Parabola,
            start: 0.0,
            parameters: vec![
                Measured::new(0.0, 0.001),
                Measured::new(4.9, 0.01),
                Measured::new(-9.81, 0.02),
            ],
            rms: 0.0,
            offsets: Vec::new(),
            doubts: Vec::new(),
        };
        let told = parameters(&fit, Axis::Y, "m");
        assert_eq!(told[0].1, "y0");
        assert_eq!(told[2].0, "Acceleration");
        assert_eq!(told[2].2, "−9.810 ± 0.039 m s⁻²");
        assert_eq!(equation(Model::Parabola, Axis::Y), "y = y0 + v0 t + ½ a t²");
    }

    #[test]
    fn numbers_of_a_curve_that_misses_its_points_have_no_plus_or_minus() {
        let fit = Fit {
            model: Model::Line,
            start: 0.0,
            // So large an uncertainty would call for metres.
            parameters: vec![Measured::new(-1.42e-4, 0.5), Measured::new(-1.406, 0.006)],
            rms: 0.0,
            offsets: Vec::new(),
            doubts: vec![Doubt::Misses],
        };
        let told = parameters(&fit, Axis::Y, "m");
        assert_eq!(told[0].2, "−0.142 mm, uncertainty not known");
        assert_eq!(told[1].2, "−1.41 m s⁻¹, uncertainty not known");
    }

    #[test]
    fn a_small_or_large_length_is_told_in_a_unit_that_suits_it() {
        for (value, half, unit, expected) in [
            (1.42e-4, 0.38e-4, "m", "0.142 ± 0.038 mm"),
            (-1.42e-4, 0.38e-4, "m s⁻¹", "−0.142 ± 0.038 mm s⁻¹"),
            (1.0e-5, 4.6e-4, "m", "0.01 ± 0.46 mm"),
            // Nothing smaller, or it could not be compared with a graph in metres.
            (4.5e-5, 4.6e-5, "m", "0.045 ± 0.046 mm"),
            (3.0e-4, 1.0e-4, "cm", "0.0030 ± 0.0010 mm"),
            (2.5e6, 1.0e4, "m", "2500 ± 10 km"),
            // These read well as they are.
            (0.0855, 0.00046, "m", "0.08550 ± 0.00046 m"),
            (9.81, 0.05, "m s⁻²", "9.810 ± 0.050 m s⁻²"),
            // No better unit is known.
            (1.42e-4, 0.38e-4, "s", "(1.42 ± 0.38) × 10⁻⁴ s"),
            (1.42e-4, 0.38e-4, "m²", "(1.42 ± 0.38) × 10⁻⁴ m²"),
        ] {
            assert_eq!(told(Measured::new(value, half / 1.96), unit), expected);
        }
    }

    #[test]
    fn numbers_too_small_for_plain_digits_are_still_told() {
        let told = told(Measured::new(-3.2e-10, 1e-11), "m");
        assert_eq!(told, "(−3.20 ± 0.20) × 10⁻¹⁰ m");
    }

    #[test]
    fn every_number_of_every_curve_has_words() {
        for model in Model::ALL {
            let fit = Fit {
                model,
                start: 0.0,
                parameters: vec![Measured::new(1.0, 0.1); model.parameters().len()],
                rms: 0.0,
                offsets: Vec::new(),
                doubts: Vec::new(),
            };
            let told = parameters(&fit, Axis::X, "m");
            assert_eq!(told.len(), model.parameters().len(), "{model:?}");
        }
    }
}
