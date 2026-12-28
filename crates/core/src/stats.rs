//! Statistics, gradients, areas, calculated columns and averages of runs, with uncertainties.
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
//!
//! Places followed from picture to picture are off together, by how much nobody knows. Give
//! those as [`Reading::followed`]. Their errors are then added up as if each made the
//! others worse, so no link between them can make an uncertainty here too small. If their
//! errors are really separate, that is far too wide: 20 times for a mean or an area over 40
//! places, and 4 times for a gradient.
//!
//! [`Analysis::readings`](crate::analysis::Analysis::readings) gives the points of a table
//! with all of this already right.

mod average;
mod column;
mod graph;

pub use average::{Average, average};
pub use column::calculate;
pub use graph::{area, gradient};

use crate::geom::Measured;
use crate::notation::seconds;
use nalgebra::DMatrix;
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

/// A number together with where its uncertainty comes from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub value: f64,
    /// Source, and how far one standard uncertainty of it moves the value.
    errors: Vec<(usize, f64)>,
    /// Run, and the most that the errors of its places can move the value together.
    together: Vec<(u32, f64)>,
    /// The run of a place just as it was followed, and nothing worked out from one.
    run: Option<u32>,
    /// See [`Reading::in_part`].
    part: usize,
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
        "There are no points between {} and {}, so this relies on a guess at what happened there.",
        seconds(*from, 3),
        seconds(*to, 3)
    )]
    Gap { from: f64, to: f64 },
    #[error(
        "The formula changes unevenly over the size of the uncertainties here, so the uncertainty of the result is rough."
    )]
    Rough,
    #[error("The values have no uncertainties, so the result has none either.")]
    Unstated,
    #[error(
        "Neighbouring values here are off together, so they are not separate readings and have no standard error. Use the uncertainty of the mean."
    )]
    Linked,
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
    #[error(
        "Choose times between the first point at {} and the last at {}.",
        seconds(*from, 3),
        seconds(*to, 3)
    )]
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
        Self {
            value,
            errors: Vec::new(),
            together: Vec::new(),
            run: None,
            part: 0,
        }
    }

    /// A reading of one part of a motion. No curve is put through points of two parts, as
    /// between them something bounced or was knocked.
    #[must_use]
    pub fn in_part(self, part: usize) -> Self {
        Self { part, ..self }
    }

    /// A place followed from picture to picture, or its distance along one axis, with
    /// all of its own uncertainty. Places that were followed from one click have one `run`.
    ///
    /// What moves all of them alike, such as the scale and that click, is known to do so. Add
    /// it with [`Reading::with`] and leave it out of `sigma`.
    pub fn followed(value: f64, sigma: f64, run: u32) -> Self {
        Self {
            run: Some(run),
            ..Self::linked(value, sigma, run)
        }
    }

    /// A number whose error goes together with those of its `group`, by an unknown amount,
    /// such as a speed that shares points with its neighbours.
    pub fn linked(value: f64, sigma: f64, group: u32) -> Self {
        Self {
            together: vec![(group, sigma)],
            ..Self::exact(value)
        }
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
            errors: vec![(source, amount)],
            ..Self::exact(0.0)
        };
        let both = mix(self.value, [(1.0, &self), (1.0, &other)]);
        Self {
            run: self.run,
            part: self.part,
            ..both
        }
    }

    /// Numbers whose errors go together as `spread` says, such as the parameters
    /// of a [`crate::custom::CustomFit`]: how far one standard uncertainty of each
    /// independent error (columns) moves each value (rows). They take up as many
    /// sources as there are columns, from `first` on.
    pub fn spread(values: &[f64], spread: &DMatrix<f64>, first: usize) -> Vec<Self> {
        let amount = |i: usize, k: usize| spread.get((i, k)).copied().unwrap_or(f64::NAN);
        let errors = |i: usize| (0..spread.ncols()).map(move |k| (first + k, amount(i, k)));
        let reading = |(i, value): (usize, &f64)| Self {
            errors: errors(i).collect(),
            ..Self::exact(*value)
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

    /// How far one standard uncertainty of a source moves the value.
    fn amount(&self, source: usize) -> f64 {
        let of = |(s, amount): &(usize, f64)| (*s == source).then_some(*amount);
        self.errors.iter().filter_map(of).sum()
    }

    /// The errors from these sources, and all the others. If there are no others, these are
    /// all that is known of the reading, and count as its own.
    fn split(&self, sources: &BTreeSet<usize>) -> (Self, Self) {
        let of = |is_in: bool| {
            let errors = self.errors.iter();
            let errors = errors.filter(|(s, _)| sources.contains(s) == is_in);
            Self {
                errors: errors.copied().collect(),
                ..Self::exact(0.0)
            }
        };
        let own = Self {
            together: self.together.clone(),
            ..of(false)
        };
        if own.sigma() == 0.0 {
            return (Self::exact(0.0), self.clone());
        }
        (of(true), own)
    }

    /// The same errors about another value.
    fn at(self, value: f64) -> Self {
        Self { value, ..self }
    }

    pub fn sigma(&self) -> f64 {
        let errors = self.errors.iter().map(|(_, e)| e * e);
        let together = self.together.iter().map(|(_, e)| e * e);
        errors.chain(together).sum::<f64>().sqrt()
    }

    pub fn measured(&self) -> Measured {
        Measured::new(self.value, self.sigma())
    }
}

/// A value whose errors are the given multiples of the readings' errors.
fn mix<'a>(value: f64, parts: impl IntoIterator<Item = (f64, &'a Reading)>) -> Reading {
    let mut total: BTreeMap<usize, f64> = BTreeMap::new();
    let mut together: BTreeMap<u32, f64> = BTreeMap::new();
    for (share, reading) in parts {
        // No error stays none, even where a formula has no slope to multiply by.
        for (source, amount) in reading.errors.iter().filter(|(_, e)| *e != 0.0) {
            *total.entry(*source).or_default() += share * amount;
        }
        for (run, amount) in reading.together.iter().filter(|(_, e)| *e != 0.0) {
            *together.entry(*run).or_default() += (share * amount).abs();
        }
    }
    Reading {
        errors: total.into_iter().collect(),
        together: together.into_iter().collect(),
        ..Reading::exact(value)
    }
}

/// The value is the same mix of the readings as its errors are.
fn weighted(parts: &[(f64, &Reading)]) -> Reading {
    let value = parts.iter().map(|(share, r)| share * r.value).sum();
    mix(value, parts.iter().copied())
}

/// How much larger the second is. What moves both alike, such as where places are measured
/// from, drops out.
///
/// The change in a place is also the area under its velocity, and that in a velocity the area
/// under its acceleration. Take them from here where both ends are known: an [`area`] adds up
/// the errors of all the speeds between.
pub fn change(from: &Reading, to: &Reading) -> Reading {
    weighted(&[(-1.0, from), (1.0, to)])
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
    /// small; use the uncertainty of `mean`. None for a single value, and for places
    /// followed from picture to picture, which `note` then says.
    pub standard_error: Option<f64>,
    /// The lowest reading with its own uncertainty.
    pub minimum: Reading,
    pub maximum: Reading,
    pub note: Option<Note>,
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
    let is_followed = readings.iter().any(|r| !r.together.is_empty());
    let separate = deviation.as_ref().filter(|_| !is_followed);
    Ok(Summary {
        count: readings.len(),
        sum: weighted(&sum),
        mean: mix(base + offset, readings.iter().map(|r| (1.0 / n, r))),
        standard_error: separate.map(|d| d.value / n.sqrt()),
        deviation,
        minimum: lowest.clone(),
        maximum: highest.clone(),
        note: is_followed.then_some(Note::Linked),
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
    if let Some((run, _)) = readings.iter().flat_map(|r| r.together.first()).next() {
        let largest = readings.iter().map(Reading::sigma).fold(0.0, f64::max);
        return Reading {
            together: vec![(*run, largest)],
            ..Reading::exact(0.0)
        };
    }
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
