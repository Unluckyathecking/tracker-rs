//! Statistics, gradients, areas and calculated columns, with uncertainties.
//!
//! Numbers in a table often share errors. One bad point moves several speeds,
//! and a wrong scale moves every length. So a [`Reading`] carries a list of
//! independent error sources and how far one standard uncertainty of each moves
//! it. Anything worked out from readings adds those moves up source by source,
//! which gets shared errors right without anyone having to think about them.
//!
//! What is assumed: the uncertainties given are right (those from
//! [`crate::kinematics`] and [`crate::fit`] already allow for the scatter of the
//! points), different sources are independent, and times are exact.
//!
//! Speeds and accelerations given a source each lose what neighbours share through their
//! marks, and a gradient of them then gets a ± that is too small. Nothing here gives a
//! speed's share of each mark, so take the [`gradient`] of the places instead, where every
//! mark can keep a source of its own.

mod column;
mod graph;

pub use column::calculate;
pub use graph::{area, gradient};

use crate::geom::Measured;
use nalgebra::DMatrix;
use std::collections::BTreeMap;
use thiserror::Error;

/// A number together with where its uncertainty comes from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub value: f64,
    /// Source, and how far one standard uncertainty of it moves the value.
    errors: Vec<(usize, f64)>,
}

/// A result, and anything to know before trusting it.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub reading: Reading,
    pub note: Option<Note>,
}

#[derive(Clone, Copy, Debug, Error, PartialEq)]
pub enum Note {
    #[error(
        "There are no points between {from:.3} s and {to:.3} s, so this relies on a guess at what happened there."
    )]
    Gap { from: f64, to: f64 },
    #[error(
        "The formula changes unevenly over the size of the uncertainties here, so the uncertainty of the result is rough."
    )]
    Rough,
}

#[derive(Clone, Copy, Debug, Error, PartialEq)]
pub enum StatsError {
    #[error("There are no values here.")]
    Empty,
    #[error("Value {0} is missing or is not a number.")]
    Missing(usize),
    #[error("The uncertainty of value {0} is not a number.")]
    BadUncertainty(usize),
    #[error("This needs at least {0} points.")]
    TooFewPoints(usize),
    #[error("Each point needs its own time, in order.")]
    TimesOutOfOrder,
    #[error("Choose times between the first point at {from:.3} s and the last at {to:.3} s.")]
    Outside { from: f64, to: f64 },
    #[error("The formula has no value here.")]
    NoValue,
    #[error("The formula has no value close to here, so its uncertainty cannot be found.")]
    NoUncertainty,
    #[error("A formula can use at most {max} uncertain values.", max = column::MOST_UNCERTAIN)]
    TooManyValues,
}

impl Reading {
    /// A number with no uncertainty.
    pub const fn exact(value: f64) -> Self {
        let errors = Vec::new();
        Self { value, errors }
    }

    /// A number with an error of its own. Readings with the same `source` have
    /// errors that rise and fall together.
    pub fn new(value: f64, sigma: f64, source: usize) -> Self {
        Self::exact(value).with(source, sigma)
    }

    /// Add an error from another source, such as a scale that every length
    /// shares. A minus sign means it moves this value the other way.
    #[must_use]
    pub fn with(self, source: usize, amount: f64) -> Self {
        let other = Self {
            value: 0.0,
            errors: vec![(source, amount)],
        };
        mix(self.value, [(1.0, &self), (1.0, &other)])
    }

    /// Numbers whose errors go together as `spread` says, such as the parameters
    /// of a [`crate::custom::CustomFit`]: how far one standard uncertainty of each
    /// independent error (columns) moves each value (rows). They take up as many
    /// sources as there are columns, from `first` on.
    pub fn spread(values: &[f64], spread: &DMatrix<f64>, first: usize) -> Vec<Self> {
        let amount = |i: usize, k: usize| spread.get((i, k)).copied().unwrap_or(f64::NAN);
        let errors = |i: usize| (0..spread.ncols()).map(move |k| (first + k, amount(i, k)));
        let reading = |(i, value): (usize, &f64)| Self {
            value: *value,
            errors: errors(i).collect(),
        };
        values.iter().enumerate().map(reading).collect()
    }

    /// Numbers whose errors go together as a covariance matrix says, such as
    /// both coordinates of a point. They take up as many sources as there are
    /// values, from `first` on.
    ///
    /// Not for the parameters of a fit. Those can nearly make up for one another,
    /// and a covariance has too few digits to say by how much; use
    /// [`Reading::spread`].
    pub fn correlated(values: &[f64], covariance: &DMatrix<f64>, first: usize) -> Vec<Self> {
        // Cholesky's method, allowing for errors that are zero or tied together.
        let n = values.len();
        let mut root = DMatrix::<f64>::zeros(n, n);
        for i in 0..n {
            for j in 0..=i {
                let shared: f64 = (0..j).map(|k| root[(i, k)] * root[(j, k)]).sum();
                let given = covariance.get((i, j)).copied().unwrap_or(f64::NAN);
                let left = given - shared;
                root[(i, j)] = if i == j {
                    // What rounding leaves behind is not an error of its own.
                    let rounding = 1e-14 * given;
                    if left <= rounding { 0.0 } else { left.sqrt() }
                } else if root[(j, j)] == 0.0 {
                    0.0
                } else {
                    left / root[(j, j)]
                };
            }
        }
        Self::spread(values, &root, first)
    }

    pub fn sigma(&self) -> f64 {
        self.errors.iter().map(|(_, e)| e * e).sum::<f64>().sqrt()
    }

    pub fn measured(&self) -> Measured {
        Measured::new(self.value, self.sigma())
    }
}

/// A value whose errors are the given multiples of the readings' errors.
fn mix<'a>(value: f64, parts: impl IntoIterator<Item = (f64, &'a Reading)>) -> Reading {
    let mut total: BTreeMap<usize, f64> = BTreeMap::new();
    for (share, reading) in parts {
        // No error stays none, even where a formula has no slope to multiply by.
        for (source, amount) in reading.errors.iter().filter(|(_, e)| *e != 0.0) {
            *total.entry(*source).or_default() += share * amount;
        }
    }
    let errors = total.into_iter().collect();
    Reading { value, errors }
}

/// The value is the same mix of the readings as its errors are.
fn weighted(parts: &[(f64, &Reading)]) -> Reading {
    let value = parts.iter().map(|(share, r)| share * r.value).sum();
    mix(value, parts.iter().copied())
}

/// Uncertainties here are what the errors of the readings do to each number.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub count: usize,
    pub sum: Reading,
    pub mean: Reading,
    /// Spread of the values, dividing by one less than the count. It includes
    /// any scatter due to measurement. None for a single value.
    pub deviation: Option<Reading>,
    /// Standard deviation over the square root of the count. This is the
    /// uncertainty of the mean only for separate readings of one unchanging
    /// thing. Speeds at neighbouring frames share points, so for them it is too
    /// small; use the uncertainty of `mean`.
    pub standard_error: Option<f64>,
    /// The lowest reading with its own uncertainty.
    pub minimum: Reading,
    pub maximum: Reading,
}

pub fn summarise(readings: &[Reading]) -> Result<Summary, StatsError> {
    all_present(readings)?;
    let by_value = |a: &&Reading, b: &&Reading| a.value.total_cmp(&b.value);
    let lowest = readings.iter().min_by(by_value).ok_or(StatsError::Empty)?;
    let highest = readings.iter().max_by(by_value).ok_or(StatsError::Empty)?;
    let n = readings.len() as f64;
    // Measured from one of the values, large numbers keep their last digits.
    let base = lowest.value;
    let offset = readings.iter().map(|r| r.value - base).sum::<f64>() / n;
    let sum: Vec<(f64, &Reading)> = readings.iter().map(|r| (1.0, r)).collect();
    let deviation = (readings.len() > 1).then(|| deviation(readings, base, offset));
    Ok(Summary {
        count: readings.len(),
        sum: weighted(&sum),
        mean: mix(base + offset, readings.iter().map(|r| (1.0 / n, r))),
        standard_error: deviation.as_ref().map(|d| d.value / n.sqrt()),
        deviation,
        minimum: lowest.clone(),
        maximum: highest.clone(),
    })
}

fn deviation(readings: &[Reading], base: f64, offset: f64) -> Reading {
    let spare = (readings.len() - 1) as f64;
    let away = |r: &Reading| (r.value - base) - offset;
    let value = (readings.iter().map(|r| away(r).powi(2)).sum::<f64>() / spare).sqrt();
    if value > 0.0 {
        return mix(
            value,
            readings.iter().map(|r| (away(r) / (spare * value), r)),
        );
    }
    // With no spread there is no slope to follow. This is what the line above
    // tends to for independent readings.
    let square: f64 = readings.iter().map(|r| r.sigma().powi(2)).sum();
    let typical = (square / readings.len() as f64 / spare).sqrt();
    let source = readings.iter().flat_map(|r| r.errors.first()).next();
    source.map_or(Reading::exact(0.0), |(s, _)| Reading::new(0.0, typical, *s))
}

fn all_present(readings: &[Reading]) -> Result<(), StatsError> {
    if let Some(bad) = readings.iter().position(|r| !r.value.is_finite()) {
        return Err(StatsError::Missing(bad + 1));
    }
    match readings.iter().position(|r| !r.sigma().is_finite()) {
        Some(bad) => Err(StatsError::BadUncertainty(bad + 1)),
        None => Ok(()),
    }
}
