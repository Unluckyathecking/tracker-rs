//! Plain words for things the core names briefly.

use tracker_core::analysis::{unit, worded};
use tracker_core::fit::{Fit, Model};
use tracker_core::geom::Measured;
use tracker_core::project::Axis;
use tracker_core::track::Miss;

/// `m/s^2` as it is written by hand.
pub fn tidy_unit(unit: &str) -> String {
    unit.replace("^2", "²").replace("^3", "³")
}

/// What to do when tracking stops for this reason.
pub fn advice(why: Miss) -> &'static str {
    match why {
        Miss::Edge => "If it has left the picture, you are finished. If not, click it to carry on.",
        Miss::Ambiguous => "Click the right one to carry on.",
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
        Model::Parabola => "For a steady acceleration, such as falling",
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

/// Words, symbol, and value with its 95 % interval and unit, for each number in a
/// fitted curve. `scale` is the fractional uncertainty of every length. All points
/// share it, so the fit cannot see it, but it belongs in a number that is written
/// down.
pub fn parameters(
    fit: &Fit,
    axis: Axis,
    length: &str,
    scale: f64,
) -> Vec<(&'static str, String, String)> {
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
            let whole = with_scale(*value, scale * f64::from(*lengths));
            (*words, symbol, told(whole, &unit))
        })
        .collect()
}

/// Count in the fractional uncertainty that the marked length gives to a value.
pub fn with_scale(value: Measured, scale: f64) -> Measured {
    Measured::new(value.value, value.sigma.hypot(value.value * scale))
}

/// The number most people fit this curve for, by its place in [`parameters`].
pub fn main_parameter(model: Model) -> usize {
    match model {
        Model::Line => 1,
        Model::Parabola | Model::Exponential => 2,
        Model::Sine | Model::DampedSine => 3,
    }
}

/// A value with its 95 % interval and unit.
pub fn told(value: Measured, unit: &str) -> String {
    format!("{} {unit}", minus(&worded(value)))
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
        };
        let told = parameters(&fit, Axis::Y, "m", 0.0);
        assert_eq!(told[0].1, "y0");
        assert_eq!(told[2].0, "Acceleration");
        assert_eq!(told[2].2, "−9.810 ± 0.039 m/s²");
        // Two per cent on the length is two per cent on the acceleration.
        let told = parameters(&fit, Axis::Y, "m", 0.02);
        assert_eq!(told[2].2, "−9.81 ± 0.39 m/s²");
        assert_eq!(equation(Model::Parabola, Axis::Y), "y = y0 + v0 t + ½ a t²");
    }

    #[test]
    fn a_value_shares_the_uncertainty_of_the_length() {
        let whole = with_scale(Measured::new(-2.0, 0.03), 0.02);
        assert!((whole.sigma - 0.05).abs() < 1e-12);
        assert_eq!(whole.value, -2.0);
    }

    #[test]
    fn every_number_of_every_curve_has_words() {
        for model in Model::ALL {
            let fit = Fit {
                model,
                start: 0.0,
                parameters: vec![Measured::new(1.0, 0.1); model.parameters().len()],
                rms: 0.0,
            };
            let told = parameters(&fit, Axis::X, "m", 0.0);
            assert_eq!(told.len(), model.parameters().len(), "{model:?}");
        }
    }
}
