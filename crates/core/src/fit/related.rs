//! Uncertainties when the errors of neighbouring points go together.
//!
//! A lens, slow frames or a curve that isn't quite right push many points in a row the
//! same way. Such points say less than as many separate ones, and the ordinary sums
//! would claim several times too much.

use super::Datum;
use super::equations::{Meeting, take_means_out};
use crate::geom::small_sample_widening;
use nalgebra::{DMatrix, DVector};
use std::f64::consts::PI;

/// How many slow waves to look for. More would judge the noise better but miss links
/// that reach far.
const WAVES: usize = 12;

pub struct Scatter<'a> {
    runs: &'a [&'a [Datum]],
    meeting: &'a Meeting,
    pub cov: &'a DMatrix<f64>,
    /// Points beyond those needed to pin the curve down.
    freedom: usize,
    /// The points in order of time.
    order: Vec<usize>,
    /// Slow waves over that order, a row for each point.
    waves: DMatrix<f64>,
}

/// An uncertainty, and about how many linked points say as much as a separate one.
pub struct Spread {
    pub sigma: f64,
    pub linked: f64,
}

impl<'a> Scatter<'a> {
    pub fn new(
        runs: &'a [&'a [Datum]],
        meeting: &'a Meeting,
        cov: &'a DMatrix<f64>,
        freedom: usize,
    ) -> Self {
        let times: Vec<f64> = runs.iter().copied().flatten().map(|d| d.time).collect();
        let mut order: Vec<usize> = (0..times.len()).collect();
        order.sort_by(|i, j| times[*i].total_cmp(&times[*j]));
        let mut waves = DMatrix::zeros(order.len(), WAVES);
        for (rank, i) in order.iter().enumerate() {
            let turn = PI * (rank as f64 + 0.5) / order.len() as f64;
            for k in 0..WAVES {
                waves[(*i, k)] = (turn * (k + 1) as f64).cos();
            }
        }
        Self {
            runs,
            meeting,
            cov,
            freedom,
            order,
            waves,
        }
    }

    /// How many times noisier than stated the points are, if their errors are
    /// separate.
    pub fn separate(&self) -> f64 {
        (self.meeting.chi2() / self.freedom as f64).sqrt() * small_sample_widening(self.freedom)
    }

    /// Whether the points lie six times as far off as stated, and a little more where
    /// there are few to go by. Uncertainties from tracking tend to be two or three
    /// times too low, and that alone should hardly ever count.
    pub fn misses_by_far(&self) -> bool {
        const FAR: f64 = 36.0;
        const MORE: f64 = 12.0;
        self.meeting.chi2() > FAR * self.freedom as f64 + MORE
    }

    /// How much of each point's error, in units of its uncertainty, ends up in a mix of
    /// the parameters.
    pub fn shares(&self, mix: &DVector<f64>) -> DVector<f64> {
        &self.meeting.slopes * (self.cov * mix)
    }

    /// Uncertainty of a sum of such shares, never less than for separate errors.
    ///
    /// If the points miss the curve by far, it is only a lower limit. What they leave is then
    /// the wrong shape and not noise, so it can't be judged as noise, and allowing for that
    /// would make the limit too high to be true. An ordinary fit gives the least it can be.
    pub fn of(&self, shares: &DVector<f64>) -> Spread {
        let seen = self.seen(shares);
        if !self.misses_by_far() {
            return seen;
        }
        Spread {
            sigma: shares.norm() * (self.meeting.chi2() / self.freedom as f64).sqrt(),
            ..seen
        }
    }

    fn seen(&self, shares: &DVector<f64>) -> Spread {
        let size = shares.norm();
        let separate = Spread {
            sigma: size * self.separate(),
            linked: 1.0,
        };
        let link = self.link();
        // Separate errors give a link of 0 give or take this. With very few points the
        // waves are mostly curve, and say nothing.
        let usual = (self.order.len() as f64).sqrt().recip();
        if self.freedom < 2 * WAVES || link < usual {
            return separate;
        }
        let (noise, freedom) = self.slow_noise(shares);
        Spread {
            sigma: separate.sigma.max(size * noise.sqrt() * widening(freedom)),
            // The second is for links that fade evenly, and shows some that are too
            // slow for the waves.
            linked: (noise * self.freedom as f64 / self.meeting.chi2())
                .max((1.0 + link) / (1.0 - link)),
        }
    }

    /// Whether there are too few points to tell if their errors are linked. The curve
    /// itself takes up much of the slowest waves, and hides links in them.
    pub fn is_short(&self) -> bool {
        self.freedom < 3 * WAVES
    }

    /// Whether a link was found and these are too few points for its reach. Found by trying
    /// links of many lengths: with fewer, the intervals hold the truth less than nine
    /// times in ten.
    pub fn is_too_short_for(&self, spread: &Spread) -> bool {
        const ENOUGH: f64 = 20.0;
        spread.linked > 1.0 && spread.linked * ENOUGH > self.order.len() as f64
    }

    /// Correlation between the misses of neighbours in time.
    fn link(&self) -> f64 {
        let misses = &self.meeting.misses;
        let pairs = self.order.windows(2);
        pairs.map(|w| misses[w[0]] * misses[w[1]]).sum::<f64>() / self.meeting.chi2()
    }

    /// Noise in a sum over the points of their errors, each times its share, and the
    /// number of spare points that such a judgement is worth.
    ///
    /// Links between neighbours show in the slowest waves of the sum's terms, so
    /// compare those with what separate errors would give (Müller 2007, Lazarus and
    /// others 2018).
    fn slow_noise(&self, shares: &DVector<f64>) -> (f64, f64) {
        let mut waves = self.waves.clone();
        waves
            .column_iter_mut()
            .for_each(|mut wave| wave.component_mul_assign(shares));
        // Leave only what the curve could not have taken up.
        take_means_out(self.runs, &mut waves);
        let slopes = &self.meeting.slopes;
        waves -= slopes * (self.cov * slopes.tr_mul(&waves));
        let found = waves.tr_mul(&self.meeting.misses).norm_squared();
        // Waves that overlap count for fewer (Satterthwaite 1946).
        let overlap = waves.tr_mul(&waves);
        let expected = overlap.trace();
        (found / expected, expected.powi(2) / overlap.norm_squared())
    }
}

/// [`small_sample_widening`] between whole numbers.
fn widening(freedom: f64) -> f64 {
    let below = freedom.max(1.0).floor();
    let [low, high] = [0, 1].map(|more| small_sample_widening(below as usize + more));
    low + (high - low) * (freedom.max(1.0) - below)
}
