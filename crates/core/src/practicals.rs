//! School practicals: what to film, which curve to fit, and how the result follows from it.
//!
//! Each practical is one file in `practicals/`, and [`ALL`] lists them. The file says what
//! to do in words and gives a formula. All the numbers come from the curve that is fitted
//! anyway, and their uncertainties go through the formula with [`calculate`].
//!
//! Only [`momentum`] stands apart. It is about two objects, and no single curve gives it.

mod free_fall;
pub mod momentum;
mod pendulum;
mod spring;

use crate::analysis::Analysis;
use crate::calibration::Calibration;
use crate::expr::Expr;
use crate::fit::{Fit, Model};
use crate::geom::Measured;
use crate::project::{Axis, FitChoice};
use crate::stats::{Reading, calculate};
use crate::table::{Decimal, Value};
use std::f64::consts::TAU;

/// Every practical, in the order in which they are offered. The compiler has nothing to say
/// about one that is missing here, but nobody will see it.
pub const ALL: &[Practical] = &[free_fall::PRACTICAL, pendulum::PRACTICAL, spring::PRACTICAL];

/// What helps in every clip.
pub const FILM: &[&str] = &[
    "Stand the camera on something firm and point it square at the motion, not from the side.",
    "Put a ruler in the picture, as far from the camera as the motion is.",
    "Use a high frame rate and good light. Then the pictures are sharp.",
];

/// How many standard uncertainties a ± stands for.
const HALF: f64 = 1.96;

/// An error that the ± leaves out is spoken of from this part of the ± on.
const MATTERS: f64 = 0.25;

#[derive(Clone, Copy, Debug)]
pub struct Practical {
    /// Names it in a project file, so it can never change.
    pub key: &'static str,
    pub name: &'static str,
    /// One short sentence.
    pub about: &'static str,
    /// Hints for filming, besides [`FILM`].
    pub film: &'static [&'static str],
    /// What to do at each step, in a sentence or two. Without `length`, no known length
    /// in the picture is needed.
    pub length: Option<&'static str>,
    pub object: &'static str,
    pub part: &'static str,
    pub curve: &'static str,
    /// Along which axis the curve goes, and which curves will do, the usual one first.
    pub axis: Axis,
    pub curves: &'static [Model],
    /// The number of the curve that the formula uses, by its name in
    /// [`Model::parameters`]. Every one of `curves` needs to have it.
    pub reads: &'static str,
    /// What the student has measured without the video, if anything.
    pub typed: Option<Typed>,
    /// For the program, with the letters of `reads` and `typed`. In metres, kilograms and
    /// seconds.
    pub formula: &'static str,
    /// The same to read.
    pub equation: &'static str,
    /// Of the result.
    pub symbol: &'static str,
    pub unit: &'static str,
    /// A value to compare with, as an example of what to type.
    pub example: &'static str,
    /// How the result is worked out, and what that takes for granted.
    pub how: &'static str,
    /// What is wrong with the formula for this clip, if anything.
    pub check: fn(&Seen<'_>) -> Check,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Typed {
    /// As before the box: "Length of the pendulum, L".
    pub name: &'static str,
    /// Its letter in the formula.
    pub symbol: &'static str,
    pub kind: Kind,
    /// What to type, such as "82.0 cm".
    pub example: &'static str,
    /// The same for its ±.
    pub example_half: &'static str,
    /// How to measure it.
    pub how: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// In metres.
    Length,
    /// In kilograms.
    Mass,
}

/// What a check may go by.
#[derive(Clone, Copy, Debug)]
pub struct Seen<'a> {
    pub fit: &'a Fit,
    /// The typed value in metres or kilograms.
    pub typed: Option<f64>,
    /// Half the distance between the furthest places along the axis of the curve, in
    /// metres. `None` without a known length.
    pub reach: Option<f64>,
    /// How far the axes are turned, in radians.
    pub turned: f64,
    /// Whether they run along a rectangle, which need not stand upright.
    pub along_rectangle: bool,
}

/// What the formula leaves out for one clip.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Check {
    /// The most that the right result can be larger than what the formula gives, as a
    /// fraction of it.
    pub short: f64,
    /// Whether something else may make the result wrong, and nobody can tell by how much. No
    /// comparison is fair then. One of `remarks` has to say what it is.
    pub is_unsure: bool,
    /// What causes `short`, to be said if it matters beside the ±: "The swing is wide."
    pub cause: &'static str,
    /// What to say in any case.
    pub remarks: Vec<String>,
}

/// The result of one clip.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub value: f64,
    /// Standard uncertainty from what differs from clip to clip.
    pub own: f64,
    /// The same as a fraction of the value, from what clips share: placing the known length,
    /// and what was typed. More clips do not make it smaller. `None` if it cannot be told
    /// apart from the rest, which is then in `own`.
    pub shared: Option<f64>,
    /// Whether the curve misses the points, so that the uncertainty is not known.
    pub misses: bool,
    /// As in [`Check`].
    pub short: f64,
    pub is_unsure: bool,
    pub remarks: Vec<String>,
}

/// How a result stands beside a value from elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The value is within the ±.
    Agrees,
    Differs,
    /// It would be within the ± or outside it, depending on what the formula leaves out.
    CannotTell,
}

pub fn find(key: &str) -> Option<&'static Practical> {
    ALL.iter().find(|practical| practical.key == key)
}

/// Metres in this unit of length. `None` for pixels and for units that a project from
/// elsewhere may have.
pub fn metres(unit: &str) -> Option<f64> {
    match unit {
        "m" => Some(1.0),
        "cm" => Some(0.01),
        "mm" => Some(0.001),
        _ => None,
    }
}

impl Practical {
    /// Whether this is a curve that the practical can use.
    pub fn takes(&self, choice: FitChoice) -> bool {
        choice.axis == self.axis && self.curves.contains(&choice.model)
    }

    /// Whether lengths from the video are in the result, and not only times.
    pub fn reads_length(&self) -> bool {
        let numbers = self.curves.iter().flat_map(|curve| curve.parameters());
        let mut read = numbers.filter(|(name, _, _)| *name == self.reads);
        read.any(|(_, lengths, _)| *lengths != 0)
    }

    /// The result of a clip, or what to do before there is one. `fit` is what the analysis
    /// gave for `choice`, and `calibration` is that of the project.
    pub fn work_out(
        &self,
        analysis: &Analysis,
        choice: FitChoice,
        fit: &Fit,
        typed: Option<Measured>,
        calibration: &Calibration,
    ) -> Result<Found, String> {
        const NO_CURVE: &str = "This needs the right curve first.";
        if !self.takes(choice) {
            return Err(NO_CURVE.into());
        }
        let numbers = choice.model.parameters();
        let place = numbers.iter().position(|(name, _, _)| *name == self.reads);
        let place = place.ok_or(NO_CURVE)?;
        let (read, lengths) = (fit.parameters[place], numbers[place].1);
        let unit = metres(&analysis.unit);
        let size = match unit {
            _ if lengths == 0 => 1.0,
            Some(unit) => unit.powi(lengths),
            None => return Err("This needs a known length in m, cm or mm first.".into()),
        };
        let typed = match (self.typed, typed) {
            (Some(wanted), None) => return Err(format!("Type this first: {}.", wanted.name)),
            (_, typed) => typed.unwrap_or_default(),
        };

        // The error of the scale is in the number already. That of marks along a ruler holds
        // for no one fraction. They correct the lens too, so it is in times as well.
        let scale = Some(analysis.scale_error).filter(|error| error.is_finite());
        let scale = scale.map(|error| error * f64::from(lengths));
        let from_scale = (read.value * scale.unwrap_or(0.0)).abs();
        let alone = (read.sigma.powi(2) - from_scale.powi(2)).max(0.0).sqrt();
        let whole = self.calculate(
            read.value * size,
            [alone, from_scale].map(|s| s * size),
            typed,
        )?;
        let shared = self.calculate(read.value * size, [0.0, from_scale * size], typed)?;
        let value = whole.value;
        if value <= 0.0 {
            return Err(format!(
                "This clip gives {} below zero, so something is the wrong way round. Check \
                 that y points up, and that only the right part of the clip is used.",
                self.symbol
            ));
        }

        let turned = calibration.angle;
        let seen = Seen {
            fit,
            typed: self.typed.map(|_| typed.value),
            reach: unit.and_then(|unit| Some(unit * reach(analysis, choice)?)),
            turned: turned - TAU * (turned / TAU).round(),
            along_rectangle: calibration.has_rectangle(),
        };
        let Check {
            short,
            is_unsure,
            cause,
            mut remarks,
        } = (self.check)(&seen);
        if short * value > MATTERS * HALF * whole.sigma {
            remarks.insert(
                0,
                format!(
                    "{cause} That makes {} up to {} % too small, which the ± does not count.",
                    self.symbol,
                    two_figures(100.0 * short)
                ),
            );
        }
        let apart = scale.map_or(0.0, |_| shared.sigma);
        Ok(Found {
            value,
            own: (whole.sigma.powi(2) - apart.powi(2)).max(0.0).sqrt(),
            shared: scale.map(|_| shared.sigma / value),
            misses: fit.value(read).is_none_or(Value::is_not_known),
            short,
            is_unsure,
            remarks,
        })
    }

    /// Put the number of the curve, with its own error and that of the scale, and the typed
    /// one into the formula.
    fn calculate(
        &self,
        read: f64,
        [alone, scale]: [f64; 2],
        typed: Measured,
    ) -> Result<Measured, String> {
        let symbol = self.typed.map_or("typed", |typed| typed.symbol);
        let formula = Expr::parse(self.formula, &[self.reads, symbol]);
        let formula = formula.map_err(|why| why.to_string())?;
        let inputs = [
            Reading::new(read, alone, 0).with(1, scale),
            Reading::new(typed.value, typed.sigma, 2),
        ];
        let answer = calculate(&formula, &inputs).map_err(|why| why.to_string())?;
        Ok(answer.reading.measured())
    }

    /// A result as it is shown, with ± and unit.
    pub fn told(&self, result: Measured, misses: bool) -> String {
        let value = Value::measured(result);
        let value = value.map(|value| if misses { value.not_known() } else { value });
        value.map_or("too large to show".into(), |value| {
            value.with_unit(Decimal::Point, self.unit)
        })
    }
}

impl Found {
    /// For [`compare`].
    pub fn limit(&self) -> Option<f64> {
        (!self.is_unsure).then_some(self.short)
    }

    /// With the whole uncertainty.
    pub fn measured(&self) -> Measured {
        let shared = self.shared.unwrap_or(0.0) * self.value;
        Measured::new(self.value, self.own.hypot(shared))
    }
}

/// Compare a result with a value from elsewhere, which is taken as exact. The right result
/// may be larger by the fraction `short` at most, or by nobody knows how much without one.
pub fn compare(result: Measured, short: Option<f64>, known: f64) -> Verdict {
    let Some(short) = short else {
        return Verdict::CannotTell;
    };
    let half = HALF * result.sigma;
    let most = result.value * (1.0 + short);
    let is_near = |value: f64| (value - known).abs() <= half;
    if is_near(result.value) && is_near(most) {
        Verdict::Agrees
    } else if known < result.value - half || known > most + half {
        Verdict::Differs
    } else {
        Verdict::CannotTell
    }
}

/// Half the distance between the furthest places that the curve uses, along its axis.
fn reach(analysis: &Analysis, choice: FitChoice) -> Option<f64> {
    let (from, to) = analysis.fitted_between(choice)?;
    let rows = analysis.rows.iter();
    let rows = rows.filter(|row| (from..=to).contains(&row.state.time));
    let along = rows.map(|row| match choice.axis {
        Axis::X => row.state.position.x.value,
        Axis::Y => row.state.position.y.value,
    });
    let least = along.clone().reduce(f64::min)?;
    Some((along.reduce(f64::max)? - least) / 2.0)
}

/// How much shorter the square of the period would be if the swing did not die away, as a
/// fraction. Only the curve that fades can tell.
fn fading(fit: &Fit) -> f64 {
    if fit.model != Model::DampedSine {
        return 0.0;
    }
    let named = |name: &str| {
        let place = fit.model.parameters().iter().position(|p| p.0 == name);
        place.map(|place| fit.parameters[place].value)
    };
    match (named("T"), named("tau")) {
        (Some(period), Some(tau)) => (period / (TAU * tau)).powi(2),
        _ => 0.0,
    }
}

fn two_figures(number: f64) -> String {
    let rounded: f64 = format!("{number:.1e}").parse().unwrap_or(number);
    rounded.to_string()
}

#[cfg(test)]
mod tests;
