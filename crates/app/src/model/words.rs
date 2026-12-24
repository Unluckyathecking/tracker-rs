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
        Model::Cubic => "Cubic",
    }
}

/// When to use a curve.
pub fn curve_hint(model: Model) -> &'static str {
    match model {
        Model::Line => "For a steady velocity",
        Model::Parabola => "For a steady acceleration, such as falling",
        Model::Sine => "For something that swings or bounces on a spring",
        Model::DampedSine => "For a swing that dies away",
        Model::Exponential => "For something that slows towards a limit",
        Model::Cubic => "For an acceleration that changes steadily",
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
        Model::Cubic => format!("{s} = {s}0 + v0 t + ½ a0 t² + ⅙ j t³"),
    }
}

/// Words, symbol, and value with its 95 % interval and unit, for each number in a
/// fitted curve.
pub fn parameters(fit: &Fit, axis: Axis, length: &str) -> Vec<(&'static str, String, String)> {
    let words: &[&str] = match fit.model {
        Model::Line => &["Start position", "Velocity"],
        Model::Parabola => &["Start position", "Start velocity", "Acceleration"],
        Model::Sine => &["Middle", "Amplitude", "Phase", "Period"],
        Model::DampedSine => &[
            "Middle",
            "Start amplitude",
            "Phase",
            "Period",
            "Fading time",
        ],
        Model::Exponential => &["Final position", "Distance to go", "Rate"],
        Model::Cubic => &[
            "Start position",
            "Start velocity",
            "Start acceleration",
            "Change of acceleration",
        ],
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
            (*words, symbol, told(*value, &unit))
        })
        .collect()
}

/// The number most people fit this curve for, by its place in [`parameters`].
pub fn main_parameter(model: Model) -> usize {
    match model {
        Model::Line => 1,
        Model::Parabola | Model::Exponential => 2,
        Model::Sine | Model::DampedSine | Model::Cubic => 3,
    }
}

/// A value with its 95 % interval and unit.
pub fn told(value: Measured, unit: &str) -> String {
    let number = Value::measured(value).map_or("not known".into(), |v| v.rounded(Decimal::Point));
    format!("{} {unit}", minus(&number)).trim_end().to_owned()
}

/// A true minus sign is as wide as a plus and does not look like a dash.
fn minus(number: &str) -> String {
    number.replace('-', "−")
}

#[cfg(test)]
mod tests {
    use super::*;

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
        };
        let told = parameters(&fit, Axis::Y, "m");
        assert_eq!(told[0].1, "y0");
        assert_eq!(told[2].0, "Acceleration");
        assert_eq!(told[2].2, "−9.810 ± 0.039 m s⁻²");
        assert_eq!(equation(Model::Parabola, Axis::Y), "y = y0 + v0 t + ½ a t²");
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
            };
            let told = parameters(&fit, Axis::X, "m");
            assert_eq!(told.len(), model.parameters().len(), "{model:?}");
        }
    }
}
