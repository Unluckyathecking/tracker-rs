//! Fit a typed curve to the points of a graph, whose errors go together.
//!
//! The uncertainties come from the same rules as those of the ready-made curves in
//! [`crate::fit`]: they allow for neighbours that are off together, for runs that were each
//! followed from a click of their own, and for what moves many points at once.

use super::search::{Place, settle_with_care};
use super::work::Job;
use super::{Curve, CustomError, check, no_value, start};
use crate::expr::Powers;
use crate::fit::{Datum, Doubt, Scatter, Spread, Together, doubts, with_scatter};
use crate::geom::Measured;
use nalgebra::DVector;

/// The points of a graph, with what their errors have in common.
/// [`Analysis::points`](crate::analysis::Analysis::points) makes them.
#[derive(Clone, Debug, PartialEq)]
pub struct Points {
    /// Each in order of time. Every run but the first may lie a little off the curve. A
    /// later run of one point tells the curve nothing.
    pub(crate) runs: Vec<Vec<Datum>>,
    /// One for each run.
    pub(crate) together: Vec<Together>,
    /// For each separate error that points share, how far one standard error of it moves
    /// every point, run by run.
    pub(crate) shared: Vec<Vec<Vec<f64>>>,
    /// Which point of the first run the values count from, if one does.
    pub(crate) zero: Option<usize>,
    /// Whether each was marked by itself, so that few of them hide no link.
    pub(crate) is_separate: bool,
    /// Powers of length and time in the unit of the values.
    pub(crate) powers: Powers,
}

impl Points {
    /// The first and the last time, if there are any points.
    pub fn span(&self) -> Option<(f64, f64)> {
        let times = || self.runs.iter().flatten().map(|datum| datum.time);
        Some((times().reduce(f64::min)?, times().reduce(f64::max)?))
    }

    /// Whether all that is known of them can be used.
    pub fn check(&self) -> Result<(), CustomError> {
        let drifts = self.together.iter().flat_map(|run| &run.drift);
        let shared = self.shared.iter().flatten().flatten();
        if !shared.chain(drifts).all(|moved| moved.is_finite()) {
            return Err(CustomError::UnclearScale);
        }
        // That there are none is told with how many it takes.
        match &self.runs.concat()[..] {
            [] => Ok(()),
            data => check(data, &[], 0),
        }
    }
}

/// A typed curve that was fitted to the points of a graph.
#[derive(Clone, Debug)]
pub struct PointsFit {
    /// In the order of [`Curve::parameters`], with those that were held.
    pub parameters: Vec<Measured>,
    /// Powers of length and time in the unit of each. None where nobody can tell.
    pub powers: Vec<Option<Powers>>,
    /// Typical distance of a point from the curve, less its run's offset.
    pub rms: f64,
    /// How many points the curve goes by.
    pub count: usize,
    /// How far each run lies above the curve. None for the first, which it goes through.
    pub offsets: Vec<Option<Measured>>,
    /// What to know before trusting the result.
    pub doubts: Vec<Doubt>,
}

impl PointsFit {
    /// The parameters alone, as [`Curve::at`] takes them.
    pub fn values(&self) -> Vec<f64> {
        self.parameters.iter().map(|m| m.value).collect()
    }
}

/// Find the parameters that are not `held`. For those that have no starting value, many are
/// tried, and the curve that comes nearest to the points counts.
///
/// This can take seconds. It ends soon after `is_wanted` says no, with any error.
pub fn fit_points(
    curve: &Curve,
    points: &Points,
    held: &[Option<f64>],
    starts: &[Option<f64>],
    is_wanted: &dyn Fn() -> bool,
) -> Result<PointsFit, CustomError> {
    points.check()?;
    let rest = curve.holding(held)?;
    let count = rest.parameters.len();
    let is_free = |k: &usize| held.get(*k).copied().flatten().is_none();
    let free: Vec<usize> = (0..curve.parameters.len()).filter(is_free).collect();
    let starts: Vec<Option<f64>> = free
        .iter()
        .map(|k| starts.get(*k).copied().flatten())
        .collect();

    let used: Vec<usize> = (0..points.runs.len())
        .filter(|k| *k == 0 || points.runs[*k].len() > 1)
        .collect();
    let data: Vec<Datum> = used.iter().flat_map(|k| points.runs[*k].clone()).collect();
    let mut left = &data[..];
    let mut runs = Vec::new();
    for k in &used {
        let (run, after) = left.split_at(points.runs[*k].len());
        runs.push(run);
        left = after;
    }
    let unknown = count + used.len().saturating_sub(1);
    if data.len() <= unknown {
        return Err(CustomError::TooFewPoints(unknown + 1));
    }
    check(&data, &vec![0.0; count], count)?;
    let mut job = Job::in_runs(&rest, &data, runs.clone(), is_wanted);
    if !job.is_reasonable() {
        return Err(CustomError::TooMuchWork);
    }
    let powers = curve.powers(points.powers, held);
    let powers = powers.unwrap_or_else(|| vec![None; curve.parameters.len()]);
    let kinds: Vec<Option<Powers>> = free.iter().map(|k| powers[*k]).collect();
    let best = search(&mut job, &kinds, &starts)?;

    let together: Vec<&Together> = used.iter().map(|k| &points.together[*k]).collect();
    // Row by row, how far each separate error of the points moves a parameter.
    let turn = best.spread(1.0);
    let sigmas = DVector::from_iterator(data.len(), data.iter().map(|d| d.sigma));
    let shares: Vec<DVector<f64>> = (0..count)
        .map(|k| &best.directions * turn.row(k).transpose())
        .collect();
    let shared: Vec<DVector<f64>> = points
        .shared
        .iter()
        .map(|moved| {
            let moved = used.iter().flat_map(|k| moved[*k].iter().copied());
            DVector::from_iterator(data.len(), moved)
        })
        .collect();
    let (spreads, offsets, doubts) = with_scatter(
        &runs,
        &together,
        best.directions.clone(),
        best.misses.clone(),
        |scatter| {
            let of = |shares: &DVector<f64>| {
                let mut own = shares.clone();
                let all = shares.component_div(&sigmas);
                if let Some(zero) = points.zero {
                    // The error of that point is in all the others instead.
                    own[zero] -= all.sum() * sigmas[zero];
                }
                let spread = scatter.of(&own);
                let moves = shared.iter().map(|moved| moved.dot(&all));
                Spread {
                    sigma: moves.fold(spread.sigma, f64::hypot),
                    ..spread
                }
            };
            let spreads: Vec<Spread> = shares.iter().map(of).collect();
            let offsets = offsets(points, &rest, &best, &shares, scatter);
            let mut doubts = doubts(scatter, &spreads);
            if points.is_separate {
                doubts.retain(|doubt| *doubt != Doubt::TooShort);
            }
            (spreads, offsets, doubts)
        },
    );
    let mut parameters: Vec<Measured> = held
        .iter()
        .map(|value| Measured::new(value.unwrap_or_default(), 0.0))
        .collect();
    parameters.resize(curve.parameters.len(), Measured::default());
    for ((k, value), spread) in free.iter().zip(best.parameters.iter()).zip(&spreads) {
        parameters[*k] = Measured::new(*value, spread.sigma);
    }
    let is_known = |m: &Measured| m.value.is_finite() && m.sigma.is_finite();
    if !parameters
        .iter()
        .chain(offsets.iter().flatten())
        .all(is_known)
    {
        return Err(CustomError::NotSettled);
    }
    let square = best.misses.component_mul(&sigmas).norm_squared();
    Ok(PointsFit {
        parameters,
        powers,
        rms: (square / data.len() as f64).sqrt(),
        count: data.len(),
        offsets,
        doubts,
    })
}

/// How far each run but the first lies above the curve. The noise in the mean of a run has
/// no part in the curve, since its offset was free, so the two are separate errors.
fn offsets(
    points: &Points,
    curve: &Curve,
    best: &Place,
    shares: &[DVector<f64>],
    scatter: &Scatter,
) -> Vec<Option<Measured>> {
    let mut from = 0;
    let of = |(k, run): (usize, &Vec<Datum>)| {
        let is_used = k == 0 || run.len() > 1;
        let start = from;
        from += if is_used { run.len() } else { 0 };
        if k == 0 {
            return None;
        }
        let weight: f64 = run.iter().map(|d| d.sigma.powi(-2)).sum();
        let mut value = 0.0;
        let mut of_curve = DVector::zeros(best.misses.len());
        for d in run {
            let part = d.sigma.powi(-2) / weight;
            value += part * (d.value - curve.at(best.parameters.as_slice(), d.time));
            let slopes = curve.slopes(best.parameters.as_slice(), d.time);
            for (slope, shares) in slopes.iter().zip(shares) {
                of_curve += shares * (part * slope);
            }
        }
        let own = if is_used {
            let mut mean = DVector::zeros(best.misses.len());
            for (i, d) in run.iter().enumerate() {
                mean[start + i] = (d.sigma * weight).recip();
            }
            scatter.of(&mean).sigma
        } else {
            run[0].sigma * scatter.separate()
        };
        Some(Measured::new(value, own.hypot(scatter.of(&of_curve).sigma)))
    };
    points.runs.iter().enumerate().map(of).collect()
}

/// The best place that any of the starting values leads to.
fn search(
    job: &mut Job,
    kinds: &[Option<Powers>],
    starts: &[Option<f64>],
) -> Result<Place, CustomError> {
    let tried = start::find(job, kinds, starts);
    let mut best: Option<Place> = None;
    let mut first_error = None;
    for start in &tried {
        if best.is_some() && !(job.may_go_on() && job.part_done() < 0.5) {
            break;
        }
        match settle_with_care(job, start) {
            Ok(place) => {
                if best.as_ref().is_none_or(|best| is_better(&place, best)) {
                    best = Some(place);
                }
            }
            Err(error) => first_error = first_error.or(Some(error)),
        }
    }
    let error = || match tried.first() {
        Some(start) if Place::new(job, start.clone(), None).is_none() => {
            no_value(job.curve, job.data, start)
        }
        _ => first_error.unwrap_or(CustomError::NotSettled),
    };
    best.ok_or_else(error)
}

/// Nearer to the points. Of two that are equally near, such as a wave with a phase of one
/// turn more, the one with fewer minus signs and then the one with smaller numbers.
fn is_better(new: &Place, old: &Place) -> bool {
    const SAME: f64 = 1e-6;
    if (new.chi2 - old.chi2).abs() > SAME * (new.chi2 + old.chi2) {
        return new.chi2 < old.chi2;
    }
    let below = |place: &Place| place.parameters.iter().filter(|v| **v < 0.0).count();
    let size = |place: &Place| place.parameters.iter().map(|v| v.abs()).sum::<f64>();
    let (less, more) = (
        below(new).cmp(&below(old)),
        size(new) < size(old) * (1.0 - SAME),
    );
    less.is_lt() || (less.is_eq() && more)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_error_that_nobody_knows_is_refused() {
        let run: Vec<Datum> = (0..10)
            .map(|k| Datum {
                time: f64::from(k),
                value: f64::from(k * k),
                sigma: 0.1,
            })
            .collect();
        let mut points = Points {
            together: vec![Together {
                drift: vec![0.0; run.len()],
                ..Together::default()
            }],
            shared: vec![vec![vec![0.0; run.len()]]],
            runs: vec![run],
            zero: None,
            is_separate: true,
            powers: [1.0, 0.0],
        };
        let curve = Curve::parse("a + b*t^2", "t").unwrap();
        let fit = |points: &Points| fit_points(&curve, points, &[None; 2], &[None; 2], &|| true);
        assert_eq!(points.check(), Ok(()));
        assert!(fit(&points).is_ok());
        points.shared[0][0][3] = f64::NAN;
        assert_eq!(points.check(), Err(CustomError::UnclearScale));
        assert_eq!(fit(&points).unwrap_err(), CustomError::UnclearScale);
    }
}
