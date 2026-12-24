//! A link between the errors of neighbouring points that is allowed for unseen.
//!
//! Tracking puts neighbouring frames off together, and a short clip hides that: the curve
//! bends along with the error, and the points look better than they are.

use super::equations::Meeting;
use super::related::widening;
use super::{Datum, median_step};
use nalgebra::{DMatrix, DVector};

pub struct Assumed {
    /// How much of the error of the point before it in its run each point keeps.
    kept: Vec<f64>,
    /// Real scatter over the stated, widened for how little there is to judge it by.
    level: f64,
}

impl Assumed {
    /// `links` holds one for each run. None if they are all zero.
    pub fn new(
        runs: &[&[Datum]],
        links: &[f64],
        meeting: &Meeting,
        cov: &DMatrix<f64>,
    ) -> Option<Self> {
        if links.iter().all(|link| *link == 0.0) {
            return None;
        }
        let step = median_step(runs);
        let kept = runs.iter().zip(links).flat_map(|(run, link)| {
            let kept = |p: &[Datum]| link.powf((p[1].time - p[0].time) / step);
            std::iter::once(0.0).chain(run.windows(2).map(kept))
        });
        let mut assumed = Self {
            kept: kept.collect(),
            level: 1.0,
        };
        let (left, square) = assumed.left(runs, &(&meeting.slopes * cov.clone().cholesky()?.l()));
        if !(left > 0.0 && square > 0.0) {
            return None;
        }
        assumed.level = (meeting.chi2() / left).sqrt() * widening(left * left / square);
        Some(assumed)
    }

    /// What such errors leave about the curve, on average, and the variance of that over
    /// twice their own squared. Together they say how many spare points it is worth
    /// (Satterthwaite 1946).
    ///
    /// `curve` holds all that the curve takes up, in columns of length one and at right
    /// angles. An offset takes up the mean of its run, and there can be very many of those,
    /// but no link reaches from one run to the next.
    fn left(&self, runs: &[&[Datum]], curve: &DMatrix<f64>) -> (f64, f64) {
        let linked = self.linked(curve);
        let shared = curve.tr_mul(&linked);
        let mut left = self.kept.len() as f64 - shared.trace();
        let mut square = self.squares() - 2.0 * linked.norm_squared() + shared.norm_squared();
        let means = DMatrix::from_column_slice(self.kept.len(), 1, &means(runs));
        let linked = self.linked(&means);
        let mut from = runs[0].len();
        for run in &runs[1..] {
            let part = |m: &DMatrix<f64>| m.rows(from, run.len()).into_owned();
            let (mean, linked) = (part(&means), part(&linked));
            let own = mean.dot(&linked);
            left -= own;
            square += own * own - 2.0 * linked.norm_squared()
                + 2.0 * part(curve).tr_mul(&linked).norm_squared();
            from += run.len();
        }
        (left, square)
    }

    /// Uncertainty of a sum of the points' errors, each times its share.
    pub fn sigma(&self, shares: &DVector<f64>) -> f64 {
        let columns = DMatrix::from_column_slice(shares.len(), 1, shares.as_slice());
        let variance = shares.dot(&self.linked(&columns).column(0));
        self.level * variance.max(0.0).sqrt()
    }

    /// The columns times the correlations of the points.
    fn linked(&self, columns: &DMatrix<f64>) -> DMatrix<f64> {
        let mut sums = columns.clone();
        for (from, mut to) in columns.column_iter().zip(sums.column_iter_mut()) {
            let mut before = 0.0;
            for i in 0..from.len() {
                before = self.kept[i] * before + from[i];
                to[i] = before;
            }
            let mut after = 0.0;
            for i in (1..from.len()).rev() {
                after = self.kept[i] * (after + from[i]);
                to[i - 1] += after;
            }
        }
        sums
    }

    /// Sum of the squares of all correlations.
    fn squares(&self) -> f64 {
        let (mut sum, mut before) = (0.0, 0.0);
        for kept in &self.kept {
            before = kept * kept * (before + 1.0);
            sum += 1.0 + 2.0 * before;
        }
        sum
    }
}

/// For each run but the first, what its offset takes up, of length one.
fn means(runs: &[&[Datum]]) -> Vec<f64> {
    let of = |(k, run): (usize, &&[Datum])| {
        let size = run.iter().map(|d| d.sigma.powi(-2)).sum::<f64>().sqrt();
        let scale = if k == 0 { 0.0 } else { size.recip() };
        run.iter().map(|d| scale / d.sigma).collect::<Vec<_>>()
    };
    runs.iter().enumerate().flat_map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_match_the_whole_matrix_of_correlations() {
        let kept = vec![0.0, 0.8, 0.5, 0.0, 0.9, 0.7];
        let assumed = Assumed { kept, level: 1.0 };
        let whole = DMatrix::from_fn(6, 6, |i: usize, j: usize| {
            (i.min(j) + 1..=i.max(j)).map(|k| assumed.kept[k]).product()
        });
        let columns = DMatrix::from_fn(6, 2, |i, j| ((i + 2) * (j + 3)) as f64 % 5.0 - 1.7);
        assert!((assumed.linked(&columns) - &whole * &columns).norm() < 1e-12);
        assert!((assumed.squares() - whole.norm_squared()).abs() < 1e-12);
        let shares = columns.column(1).into_owned();
        let variance = shares.dot(&(&whole * &shares));
        assert!((assumed.sigma(&shares) - variance.sqrt()).abs() < 1e-12);
    }
    #[test]
    fn what_is_left_matches_the_whole_matrix() {
        let datum = |i: usize| Datum {
            time: i as f64,
            value: 0.0,
            sigma: 1.0 + (i % 3) as f64,
        };
        let data: Vec<Datum> = (0..12).map(datum).collect();
        let runs = [&data[..5], &data[5..9], &data[9..]];
        let kept = (0..12).map(|i| if [0, 5, 9].contains(&i) { 0.0 } else { 0.8 });
        let assumed = Assumed {
            kept: kept.collect(),
            level: 1.0,
        };
        let mut slopes = DMatrix::from_fn(12, 2, |i, j| (i as f64).powi(j as i32) / data[i].sigma);
        super::super::equations::take_means_out(&runs, &mut slopes);
        let curve = slopes.qr().q();
        let whole = assumed.linked(&DMatrix::identity(12, 12));
        let mut left = DMatrix::<f64>::identity(12, 12) - &curve * curve.transpose();
        super::super::equations::take_means_out(&runs, &mut left);
        let shown = left * whole;
        let (sum, square) = assumed.left(&runs, &curve);
        assert!((sum - shown.trace()).abs() < 1e-9);
        assert!((square - (&shown * &shown).trace()).abs() < 1e-9);
    }
}
