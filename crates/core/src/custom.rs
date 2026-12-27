//! Fit a curve that a person has typed, such as `A*exp(-k*t) + c`.
//!
//! What is assumed: all the uncertainty is in the values and none in `t`; the
//! points' errors are independent; and their stated uncertainties are right
//! relative to one another. The overall noise level comes from the scatter about
//! the curve, as in [`crate::fit`], with a warning when that is far more than the
//! uncertainties stated. `t` is used exactly as given, not counted from the first
//! point.
//!
//! None of that holds for the points of a followed object, whose errors go together. Fit
//! those with [`fit_points`], which also looks for starting values.

mod pairs;
mod points;
mod search;
mod start;
mod work;

use crate::expr::{Expr, ExprError, Powers, unknown_names};
use crate::fit::Datum;
use crate::geom::{Measured, small_sample_widening};
use nalgebra::{DMatrix, DVector};
pub use pairs::{PairsDoubt, PairsError, PairsFit, Sought, fit_pairs};
pub use points::{Points, PointsFit, fit_points};
use search::{Place, settle_with_care};
use thiserror::Error;
use work::Job;

/// More than anyone needs, and few enough that a file cannot hang the program.
pub const MAX_PARAMETERS: usize = 12;

/// A curve with parameters still to be found.
#[derive(Clone, Debug)]
pub struct Curve {
    /// In the order they appear in the formula.
    pub parameters: Vec<String>,
    formula: Expr,
}

#[derive(Clone, Debug)]
pub struct CustomFit {
    /// In the order of [`Curve::parameters`]. Uncertainties include the scatter
    /// of the points about the curve.
    pub parameters: Vec<Measured>,
    /// How the parameters' errors go together: how far one standard uncertainty
    /// of each independent error (columns) moves each parameter (rows).
    ///
    /// Not multiplied out into a covariance, which has too few digits when large
    /// errors nearly cancel, as in a cubic that starts at 120 s.
    pub spread: DMatrix<f64>,
    /// Typical distance of a point from the curve.
    pub rms: f64,
    pub warning: Option<Warning>,
    curve: Curve,
}

/// Something to know before trusting a fit.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum Warning {
    #[error(
        "The points stay on one side of the curve for long stretches. It may be the wrong shape, or other starting values may fit better. The uncertainties are too small if so."
    )]
    Strays,
    #[error(
        "The points are much further from the curve than their uncertainties allow. It may be the wrong shape, other starting values may fit better, or the uncertainties given may be too small."
    )]
    Scattered,
}

#[derive(Clone, Debug, Error, PartialEq)]
pub enum CustomError {
    #[error(transparent)]
    Formula(#[from] ExprError),
    #[error("This curve does not use {0}. To multiply by it, write *{0}.")]
    NoVariable(String),
    #[error("There is nothing to find. Use a letter for each number you want, as in A*t + B.")]
    NoParameters,
    #[error("Every number is held, so there is nothing to find. Let go of one of them.")]
    AllHeld,
    #[error("Type the number that {0} is held at.")]
    HeldAtNothing(String),
    #[error("A curve can have at most {max} numbers to find.", max = MAX_PARAMETERS)]
    TooManyParameters,
    #[error("This curve needs at least {0} points.")]
    TooFewPoints(usize),
    #[error(
        "Fitting this curve to so many points is too much work. Use fewer points or a shorter formula."
    )]
    TooMuchWork,
    #[error("Point {0} needs a value and an uncertainty above zero.")]
    BadPoint(usize),
    #[error(
        "Nobody can tell how far an error in the marks of the scale moves some of these points. Check those marks, or fit another part of the graph."
    )]
    UnclearScale,
    #[error("Give a starting value for each of the {0} numbers to find.")]
    BadStart(usize),
    #[error(
        "With these starting values the curve has no value or no slope at {0}. Try others, or leave that point out."
    )]
    NoValue(f64),
    #[error("The fit did not settle on an answer. Try starting values nearer the truth.")]
    NotSettled,
    #[error(
        "Changing {} makes no difference to how well the curve fits. Check the formula, or try other starting values.", .0.join(" or ")
    )]
    NoEffect(Vec<String>),
    #[error(
        "{} cannot be told apart: changing one can be made up for by the others. Fix one of them or simplify the curve.", .0.join(" and ")
    )]
    Inseparable(Vec<String>),
}

impl Curve {
    /// Every name in the formula other than `variable` becomes a parameter.
    pub fn parse(text: &str, variable: &str) -> Result<Self, CustomError> {
        let parameters = unknown_names(text, &[variable])?;
        let mut names = vec![variable.to_owned()];
        names.extend(parameters.iter().cloned());
        let formula = Expr::parse(text, &names)?;
        if parameters.is_empty() {
            return Err(CustomError::NoParameters);
        }
        if parameters.len() > MAX_PARAMETERS {
            return Err(CustomError::TooManyParameters);
        }
        if !formula.uses(0) {
            return Err(CustomError::NoVariable(variable.to_owned()));
        }
        Ok(Self {
            parameters,
            formula,
        })
    }

    /// The same curve with some parameters held at a number, one place for each. What is
    /// left has only the others to find.
    pub fn holding(&self, held: &[Option<f64>]) -> Result<Self, CustomError> {
        let mut rest = self.clone();
        // From the last on, as each one taken out moves those after it.
        for (k, name) in self.parameters.iter().enumerate().rev() {
            let Some(value) = held.get(k).copied().flatten() else {
                continue;
            };
            if !value.is_finite() {
                return Err(CustomError::HeldAtNothing(name.clone()));
            }
            rest.formula = rest.formula.with_number(k + 1, value);
            rest.parameters.remove(k);
        }
        if rest.parameters.is_empty() {
            return Err(CustomError::AllHeld);
        }
        Ok(rest)
    }

    /// Powers of length and time in the unit of each parameter, if `t` is a time and the
    /// curve gives something in this unit. None for one that could be in any. `held` holds
    /// the numbers known already, for a curve such as `A*t^n`.
    ///
    /// None at all if no units fit, as for `4.9*t^2` when that is a length. The 4.9 has a
    /// unit of its own there.
    pub fn powers(&self, of: Powers, held: &[Option<f64>]) -> Option<Vec<Option<Powers>>> {
        self.formula
            .powers([0.0, 1.0], &[&[None], held].concat(), of)
    }

    /// Slope of the value at `t` along each parameter.
    fn slopes(&self, parameters: &[f64], t: f64) -> Vec<f64> {
        let mut slopes = self.formula.slopes(&[&[t], parameters].concat());
        slopes.remove(0);
        slopes
    }

    /// The value at `t` for these parameters, to draw a curve before fitting.
    pub fn at(&self, parameters: &[f64], t: f64) -> f64 {
        self.formula.eval(&[&[t], parameters].concat())
    }
}

impl CustomFit {
    /// The fitted curve, with the uncertainty that the parameters give it.
    pub fn at(&self, t: f64) -> Measured {
        let parameters: Vec<f64> = self.parameters.iter().map(|m| m.value).collect();
        let value = self.curve.at(&parameters, t);
        let slopes = DVector::from_vec(self.curve.slopes(&parameters, t));
        Measured::new(value, self.spread.tr_mul(&slopes).norm())
    }
}

/// Weighted least squares from the given starting values.
///
/// Like any such search this finds the best answer near where it starts, which
/// need not be the best of all. A [`Warning`] marks most wrong ones.
pub fn fit(curve: &Curve, data: &[Datum], start: &[f64]) -> Result<CustomFit, CustomError> {
    let count = curve.parameters.len();
    check(data, start, count)?;
    let mut job = Job::new(curve, data);
    if !job.is_reasonable() {
        return Err(CustomError::TooMuchWork);
    }
    let start = DVector::from_row_slice(start);
    if Place::new(&mut job, start.clone(), None).is_none() {
        return Err(no_value(curve, data, &start));
    }
    let best = settle_with_care(&mut job, &start)?;
    let freedom = data.len() - count;
    let noise = (best.chi2 / freedom as f64).sqrt() * small_sample_widening(freedom);
    let spread = best.spread(noise);
    let parameters = (0..count)
        .map(|k| Measured::new(best.parameters[k], spread.row(k).norm()))
        .collect();
    let square: f64 = data
        .iter()
        .zip(best.misses.iter())
        .map(|(d, miss)| (miss * d.sigma).powi(2))
        .sum();
    Ok(CustomFit {
        parameters,
        spread,
        rms: (square / data.len() as f64).sqrt(),
        warning: best.doubt(data),
        curve: curve.clone(),
    })
}

fn check(data: &[Datum], start: &[f64], count: usize) -> Result<(), CustomError> {
    if data.len() <= count {
        return Err(CustomError::TooFewPoints(count + 1));
    }
    let good = |d: &Datum| {
        d.time.is_finite() && d.value.is_finite() && d.sigma.is_finite() && d.sigma > 0.0
    };
    if let Some(bad) = data.iter().position(|d| !good(d)) {
        return Err(CustomError::BadPoint(bad + 1));
    }
    if start.len() != count || start.iter().any(|v| !v.is_finite()) {
        return Err(CustomError::BadStart(count));
    }
    Ok(())
}

fn no_value(curve: &Curve, data: &[Datum], start: &DVector<f64>) -> CustomError {
    let breaks = |d: &&Datum| {
        let slopes = curve.slopes(start.as_slice(), d.time);
        !curve.at(start.as_slice(), d.time).is_finite() || slopes.iter().any(|s| !s.is_finite())
    };
    match data.iter().find(breaks) {
        Some(d) => CustomError::NoValue(d.time),
        // Every point is fine alone, but the sum overflows.
        None => CustomError::NotSettled,
    }
}
