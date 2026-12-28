//! The curve through the numbers, found away from the window, and how it is told.

use super::model::{Chosen, View};
use crate::model::{Work, in_words, told, unit_of_powers};
use std::sync::Arc;
use tracker_core::custom::{Curve, CustomError, PairsError, PairsFit, Sought, fit_pairs};
use tracker_core::expr::Powers;
use tracker_core::fit::{FitError, Model, Pair};
use tracker_core::geom::Measured;
use tracker_core::notation::{self, Notation, Units};
use tracker_core::table::Value;

/// Places along the drawn curve.
const PLACES: usize = 500;

/// All that the answer depends on.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    curve: Chosen,
    pairs: Vec<Pair>,
}

#[derive(Clone, Debug)]
pub struct Found {
    pub fit: PairsFit,
    /// Along the curve, as far as the points reach.
    pub line: Vec<[f64; 2]>,
}

/// The answer to a question, or why there is none.
#[derive(Clone, Debug)]
pub struct Answered {
    pub question: Arc<Question>,
    pub found: Result<Found, String>,
}

impl Question {
    /// Or why the equation cannot be read.
    pub fn of(curve: &Chosen, view: &View) -> Result<Self, String> {
        if let Chosen::Typed(text) = curve {
            parse(text)?;
        }
        Ok(Self {
            curve: curve.clone(),
            pairs: view.pairs.clone(),
        })
    }

    pub fn work(self: &Arc<Self>, key: &'static str) -> Work {
        let question = self.clone();
        Work::new(key, move |_, is_wanted| {
            Ok(Answered {
                question: question.clone(),
                found: question.answer(is_wanted),
            })
        })
    }

    pub fn answer(&self, is_wanted: &dyn Fn() -> bool) -> Result<Found, String> {
        let find = |sought: Sought<'_>| {
            let fit = fit_pairs(sought, &self.pairs, is_wanted).map_err(|error| why(&error))?;
            let values = fit.values();
            let xs = self.pairs.iter().map(|pair| pair.x.value);
            let from = xs.clone().fold(f64::INFINITY, f64::min);
            let to = xs.fold(f64::NEG_INFINITY, f64::max);
            let line = (0..PLACES).map(|k| {
                let x = from + (to - from) * k as f64 / (PLACES - 1) as f64;
                [x, sought.at(&values, x)]
            });
            let line = line.collect();
            Ok(Found { fit, line })
        };
        match &self.curve {
            Chosen::Ready(model) => find(Sought::Ready(*model)),
            Chosen::Typed(text) => {
                let curve = parse(text)?;
                let none = vec![None; curve.parameters.len()];
                find(Sought::Typed {
                    curve: &curve,
                    held: &none,
                    starts: &none,
                })
            }
        }
    }
}

/// `x` is what is along the bottom.
fn parse(text: &str) -> Result<Curve, String> {
    if text.trim().is_empty() {
        return Err("Type an equation with x in it, and a letter for each number to find.".into());
    }
    Curve::parse(text, "x").map_err(|error| why(&error.into()))
}

fn why(error: &PairsError) -> String {
    match error {
        PairsError::Typed(CustomError::NoParameters) => {
            "There is nothing to find. Use a letter for each number you want, as in a*x + b.".into()
        }
        PairsError::Typed(CustomError::NotSettled | CustomError::BadStart(_)) => {
            "No curve like this was found near the points. Check the equation, or write a number \
             in the place of one of its letters."
                .into()
        }
        PairsError::Typed(CustomError::NoValue(x)) => format!(
            "The equation has no value or no slope at x = {}. Write it in another way, or take \
             that row out.",
            told(Measured::new(*x, 0.0), "")
        ),
        PairsError::Typed(CustomError::NoEffect(names)) => format!(
            "Changing {} makes no difference to how well the curve fits. Check the equation.",
            names.join(" or ")
        ),
        PairsError::Typed(CustomError::Inseparable(names)) => format!(
            "{} cannot be told apart: changing one can be made up for by the others. Make the \
             equation simpler, or write a number in the place of one of them.",
            names.join(" and ")
        ),
        PairsError::Ready(FitError::TooManyPoints(most)) => format!(
            "There are too many points to look for a period in. Take no more than {most}, such as \
             every tenth row."
        ),
        other => other.to_string(),
    }
}

/// With `y` for what is up the side.
pub fn equation(curve: &Chosen) -> String {
    let right = match curve {
        Chosen::Typed(text) => text.trim(),
        Chosen::Ready(Model::Line) => "a + b x",
        Chosen::Ready(Model::Parabola) => "c + b x + ½ a x²",
        Chosen::Ready(Model::Sine) => "c + A sin(2π x / T + p)",
        Chosen::Ready(Model::DampedSine) => "c + A exp(−x / τ) sin(2π x / T + p)",
        Chosen::Ready(Model::Exponential) => "c + A exp(−k x)",
    };
    format!("y = {right}")
}

fn names(curve: &Chosen) -> Vec<String> {
    let ready: &[&str] = match curve {
        Chosen::Typed(text) => return parse(text).map_or(Vec::new(), |curve| curve.parameters),
        Chosen::Ready(Model::Line) => &["Intercept a", "Gradient b"],
        Chosen::Ready(Model::Parabola) => &["c", "b", "a"],
        Chosen::Ready(Model::Sine) => &["c", "A", "p", "T"],
        Chosen::Ready(Model::DampedSine) => &["c", "A", "p", "T", "τ"],
        Chosen::Ready(Model::Exponential) => &["c", "A", "k"],
    };
    ready.iter().map(|name| (*name).into()).collect()
}

/// Someone's own numbers stay in the units of their table, whatever was chosen for those of the
/// video. Only the way that numbers are written follows.
pub fn in_own_units<T>(work: impl FnOnce() -> T) -> T {
    let units = Units::default();
    notation::within(
        Notation {
            units,
            ..notation::now()
        },
        work,
    )
}

/// Such as `Gradient b = 0.251 ± 0.004 s m⁻¹`, and which numbers have no unit that anybody
/// can work out.
pub fn numbers(curve: &Chosen, fit: &PairsFit, view: &View) -> (Vec<String>, Vec<String>) {
    let mut without = Vec::new();
    let each = names(curve).into_iter().zip(&fit.parameters);
    let told = each.zip(&fit.powers).map(|((name, number), powers)| {
        let unit = powers.and_then(|powers| unit(view, powers));
        let unit = match (unit, curve, &*name) {
            (_, Chosen::Ready(_), "p") => "rad".into(),
            (Some(unit), ..) => unit,
            (None, ..) => {
                without.push(name.clone());
                String::new()
            }
        };
        let number = match Value::measured(*number) {
            Some(value) if fit.is_known() => in_words(value, &unit),
            Some(value) => in_words(value.not_known(), &unit),
            None => "too large or too small to tell".into(),
        };
        format!("{name} = {number}")
    });
    let told = told.collect();
    let has_units = [&view.up, &view.across]
        .iter()
        .any(|axis| !axis.unit.is_empty());
    (told, without.into_iter().filter(|_| has_units).collect())
}

/// None for roots of a unit.
fn unit(view: &View, powers: Powers) -> Option<String> {
    let is_whole = |power: f64| (power - power.round()).abs() < 1e-6 && power.abs() < 100.0;
    let is_right = powers.iter().all(|power| is_whole(*power));
    let powers = powers.map(|power| power.round() as i32);
    is_right.then(|| unit_of_powers(&view.up.unit, &view.across.unit, powers))
}

/// What the ± of the numbers rests on, and how near the points are.
pub fn about(fit: &PairsFit, view: &View) -> String {
    // Two figures are enough for a typical distance.
    let far = format!("{:.1e}", fit.rms).parse().unwrap_or(fit.rms);
    let far = told(Measured::new(far, 0.0), &view.up.unit);
    let far = format!("Points are typically {far} above or below the curve.");
    if !fit.is_known() {
        return far;
    }
    let rests = match view.has_half() {
        true => {
            "The ± of these numbers is a 95 % interval. It rests on your ± and on how far the \
             points lie from the curve, whichever makes it wider. Your ± is taken to hold the \
             true value 95 times out of 100."
        }
        false => {
            "You gave no ±, so the ± of these numbers rests on the scatter alone: how far the \
             points lie from the curve. It is a 95 % interval, if this is the right curve."
        }
    };
    format!(
        "{rests} {far} An error that all points share, such as a ruler that is too long, is not in it."
    )
}
