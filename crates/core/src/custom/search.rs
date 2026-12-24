//! Find the parameters that bring a curve nearest to the points.

use super::{Curve, CustomError};
use crate::fit::Datum;
use nalgebra::{DMatrix, DVector, SVD};

/// Search with this much damping at first, and check the answer.
pub fn settle(
    curve: &Curve,
    data: &[Datum],
    start: DVector<f64>,
    damping: f64,
) -> Result<Place, CustomError> {
    let here = Place::new(curve, data, start, None).ok_or(CustomError::NotSettled)?;
    let found = search(curve, data, here, damping).parameters;
    // Look again without the memory of slopes met on the way.
    let best = Place::new(curve, data, found, None).ok_or(CustomError::NotSettled)?;
    best.distinct(&curve.parameters)?;
    if best.settled() {
        Ok(best)
    } else {
        Err(CustomError::NotSettled)
    }
}

/// Levenberg-Marquardt, with the damping set by how well each step was foreseen
/// (Nielsen 1999). Stops when the rest of the way is far below the uncertainty,
/// or when no step helps.
fn search(curve: &Curve, data: &[Datum], mut here: Place, mut damping: f64) -> Place {
    const DONE: f64 = 1e-9;
    const HOPELESS: f64 = 1e16;
    // Most fits take tens of steps. This allows thousands, but fewer for a
    // formula and table so long that a file could otherwise hang the program.
    const WORK: usize = 100_000_000;
    let most_steps = (WORK / (curve.formula.length() * data.len())).clamp(20, 5000);
    let mut growth = 2.0;
    for _ in 0..most_steps {
        if here.remaining() < DONE || damping > HOPELESS {
            break;
        }
        let parameters = here.step(damping);
        // Slopes are the slow part, so only look at them where the curve is nearer.
        let nearer = misses(curve, data, &parameters).norm_squared() < here.chi2;
        let next = nearer
            .then(|| Place::new(curve, data, parameters, Some(&here.scale)))
            .flatten();
        if let Some(next) = next {
            let gain = (here.chi2 - next.chi2) / here.foreseen(damping);
            damping *= (1.0 - (2.0 * gain - 1.0).powi(3)).max(1.0 / 3.0);
            growth = 2.0;
            here = next;
        } else {
            damping *= growth;
            growth *= 2.0;
        }
    }
    here
}

/// Point minus curve, in units of each point's uncertainty.
fn misses(curve: &Curve, data: &[Datum], parameters: &DVector<f64>) -> DVector<f64> {
    let miss = |d: &Datum| (d.value - curve.at(parameters.as_slice(), d.time)) / d.sigma;
    DVector::from_iterator(data.len(), data.iter().map(miss))
}

/// A choice of parameters, how the curve misses the points there, and which way
/// is down.
///
/// Working from the slopes themselves by singular values, not from the normal
/// equations, keeps twice the digits and shows which parameters are tangled.
pub struct Place {
    pub parameters: DVector<f64>,
    pub misses: DVector<f64>,
    pub chi2: f64,
    /// Sum of squares of the data themselves, to judge rounding by.
    size: f64,
    /// Length of each parameter's column of slopes, divided out below. During a
    /// search, the longest met so far, so that a parameter which stops mattering
    /// is not sent off to infinity (Moré 1978).
    scale: DVector<f64>,
    /// Slopes = `u * diag(singular) * v'`.
    singular: DVector<f64>,
    v: DMatrix<f64>,
    /// The misses seen along each column of `u`.
    along: DVector<f64>,
}

impl Place {
    /// None where the curve has no value or slope at some point.
    pub fn new(
        curve: &Curve,
        data: &[Datum],
        parameters: DVector<f64>,
        longest: Option<&DVector<f64>>,
    ) -> Option<Self> {
        let count = parameters.len();
        let misses = misses(curve, data, &parameters);
        let chi2 = misses.norm_squared();
        let mut slopes = DMatrix::zeros(data.len(), count);
        for (i, d) in data.iter().enumerate() {
            let row = curve.slopes(parameters.as_slice(), d.time);
            for (k, slope) in row.into_iter().enumerate() {
                slopes[(i, k)] = slope / d.sigma;
            }
        }
        if !chi2.is_finite() || slopes.iter().any(|s| !s.is_finite()) {
            return None;
        }
        let scale = DVector::from_fn(count, |k, _| {
            let length = slopes.column(k).norm();
            let longest = longest.map_or(length, |l| l[k].max(length));
            if longest == 0.0 { 1.0 } else { longest }
        });
        if scale.iter().any(|s| !s.is_finite()) {
            return None;
        }
        for (k, length) in scale.iter().enumerate() {
            slopes.column_mut(k).unscale_mut(*length);
        }
        let svd = SVD::try_new(slopes, true, true, f64::EPSILON, 1000)?;
        let along = svd.u?.tr_mul(&misses);
        Some(Self {
            parameters,
            chi2,
            size: data.iter().map(|d| (d.value / d.sigma).powi(2)).sum(),
            misses,
            scale,
            singular: svd.singular_values,
            v: svd.v_t?.transpose(),
            along,
        })
    }

    /// Directions with less effect than this, compared with the strongest, are
    /// only there through rounding.
    fn counts(&self, k: usize) -> bool {
        const LEAST: f64 = 1e-12;
        self.singular[k] > LEAST * self.singular.max()
    }

    fn step(&self, damping: f64) -> DVector<f64> {
        let down = DVector::from_fn(self.singular.len(), |k, _| {
            let s = self.singular[k];
            s * self.along[k] / (s * s + damping)
        });
        &self.parameters + (&self.v * down).component_div(&self.scale)
    }

    /// How much a step should lower `chi2` if the curve were straight.
    fn foreseen(&self, damping: f64) -> f64 {
        let fall = |k: usize| {
            let square = self.singular[k].powi(2);
            let left = damping / (square + damping);
            self.along[k].powi(2) * (1.0 - left * left)
        };
        (0..self.singular.len()).map(fall).sum()
    }

    /// Distance still to go to the bottom, as a fraction of the parameters'
    /// uncertainty (the relative offset of Bates and Watts 1981).
    fn remaining(&self) -> f64 {
        let count = self.singular.len();
        let downhill: f64 = (0..count)
            .filter(|k| self.counts(*k))
            .map(|k| self.along[k].powi(2))
            .sum();
        let flat = (self.chi2 - downhill).max(0.0);
        let freedom = (self.misses.len() - count) as f64;
        ((downhill / count as f64) / (flat / freedom)).sqrt()
    }

    fn settled(&self) -> bool {
        const NEAR: f64 = 1e-3;
        self.remaining() < NEAR || self.is_exact()
    }

    /// The curve goes through every point to ten digits, about as near as
    /// rounding allows.
    fn is_exact(&self) -> bool {
        self.chi2 <= 1e-20 * self.size
    }

    fn distinct(&self, names: &[String]) -> Result<(), CustomError> {
        let count = names.len();
        let loose: Vec<usize> = (0..count).filter(|k| !self.counts(*k)).collect();
        if loose.is_empty() {
            return Ok(());
        }
        // How far each parameter takes part in the directions that do nothing.
        const PART: f64 = 0.01;
        let share = |k: usize| -> f64 { loose.iter().map(|j| self.v[(k, *j)].powi(2)).sum() };
        let pick = |test: &dyn Fn(usize) -> bool| -> Vec<String> {
            (0..count)
                .filter(|k| test(*k))
                .map(|k| names[k].clone())
                .collect()
        };
        let idle = pick(&|k| share(k) > 1.0 - 1e-6);
        Err(if idle.is_empty() {
            CustomError::Inseparable(pick(&|k| share(k) > PART))
        } else {
            CustomError::NoEffect(idle)
        })
    }

    pub fn unscaled_covariance(&self) -> DMatrix<f64> {
        let count = self.singular.len();
        let spread = DMatrix::from_fn(count, count, |k, j| {
            self.v[(k, j)] / (self.singular[j] * self.scale[k])
        });
        &spread * spread.transpose()
    }

    /// Whether neighbouring points miss the same way more than chance allows.
    /// Independent errors give a lag-one correlation of 0 give or take
    /// `1/sqrt(n)`; three times that is about one false alarm in a thousand.
    pub fn strays(&self, data: &[Datum]) -> bool {
        if self.is_exact() {
            return false;
        }
        let mut order: Vec<usize> = (0..data.len()).collect();
        order.sort_by(|i, j| data[*i].time.total_cmp(&data[*j].time));
        let together: f64 = order
            .windows(2)
            .map(|w| self.misses[w[0]] * self.misses[w[1]])
            .sum();
        together / self.chi2 > 3.0 / (data.len() as f64).sqrt()
    }
}
