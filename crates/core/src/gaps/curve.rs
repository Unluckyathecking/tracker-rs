//! Polynomials in time through measured points, both coordinates at once.

use crate::geom::{Cov2, Point};
use crate::kinematics::Sample;
use nalgebra::{DMatrix, DVector};

/// No track is free of error: the least the scatter is taken to be, as a share of
/// the stated uncertainties.
const LEAST_SCATTER: f64 = 0.1;

/// A measured point and how much it counts.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub time: f64,
    pub position: Point,
    /// One over the stated variance, averaged over directions.
    weight: f64,
}

/// The usable samples, with their stated uncertainties as relative weights.
pub fn observed(samples: &[Sample]) -> Vec<Seen> {
    let variance = |s: &Sample| (s.cov.xx + s.cov.yy) / 2.0;
    let usable: Vec<&Sample> = samples
        .iter()
        .filter(|s| s.time.is_finite() && s.position.is_finite() && variance(s).is_finite())
        .collect();
    let typical = median(usable.iter().map(|s| variance(s)).collect()).unwrap_or(0.0);
    // One point claiming perfection must not outweigh the rest.
    let least = (typical * 1e-4).max(1e-24);
    usable
        .iter()
        .map(|s| Seen {
            time: s.time,
            position: s.position,
            weight: 1.0 / variance(s).max(least),
        })
        .collect()
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied()
}

/// The usual scatter of a track about short cubics, as a multiple of the stated
/// variances. The middle one of many short runs, so that a few bounces do not
/// count. None if there is no unbroken run of `run` points.
pub fn usual_noise(points: &[Seen], run: usize) -> Option<f64> {
    let spacing = median(points.windows(2).map(|p| p[1].time - p[0].time).collect())?;
    let longest = 1.5 * spacing * (run - 1) as f64;
    let runs = points
        .windows(run)
        .filter(|w| w[run - 1].time - w[0].time <= longest)
        .filter_map(|w| Curve::through(w, 3).map(|c| c.noise()))
        .collect();
    // With two spare points in two directions, the middle value lies at this
    // share of the mean (chi-squared with 4 degrees of freedom).
    const MIDDLE: f64 = 0.839;
    median(runs).map(|m| (m / MIDDLE).max(LEAST_SCATTER.powi(2)))
}

/// How seldom noise alone may be taken for something real.
#[derive(Clone, Copy)]
pub enum Chance {
    OneIn10,
    OneIn100,
    OneIn1000,
}

/// A real change is larger than measured by more than this many standard
/// uncertainties only 2 times in 100.
pub const SURELY: f64 = 2.05;

/// A sudden change allowed for between the two sides of a gap.
#[derive(Clone, Copy)]
pub enum Break {
    /// A jump in place, which is what a pause leaves behind.
    Place = 1,
    /// A jump in place and one in velocity.
    PlaceAndVelocity = 2,
}

/// A weighted least-squares polynomial. Both coordinates share the powers of
/// time, so turning the axes turns the curve and changes nothing else.
pub struct Curve {
    middle: f64,
    half: f64,
    base: Point,
    /// When and how the curve may break, if at all.
    broken: Option<(f64, Break)>,
    /// Covariance of the coefficients for points of unit scatter.
    shares: DMatrix<f64>,
    /// One column for each coordinate.
    parts: DMatrix<f64>,
    /// Weighted sum of products of the misses.
    misses: Cov2,
    freedom: usize,
}

impl Curve {
    /// None without points to spare, or if they do not pin the curve down.
    pub fn through(points: &[Seen], degree: usize) -> Option<Self> {
        Self::fitted(points, degree + 1, None)
    }

    /// The same curve again, but free to break at a time between the points.
    pub fn broken(&self, points: &[Seen], at: f64, by: Break) -> Option<Self> {
        Self::fitted(points, self.shares.nrows() + by as usize, Some((at, by)))
    }

    fn fitted(points: &[Seen], terms: usize, broken: Option<(f64, Break)>) -> Option<Self> {
        let freedom = points.len().checked_sub(terms).filter(|f| *f > 0)?;
        let (first, last) = (points[0].time, points[points.len() - 1].time);
        let mut curve = Self {
            middle: (first + last) / 2.0,
            half: (last - first) / 2.0,
            base: points[0].position,
            broken,
            shares: DMatrix::zeros(terms, terms),
            parts: DMatrix::zeros(terms, 2),
            misses: Cov2::default(),
            freedom,
        };
        let mut normal = DMatrix::<f64>::zeros(terms, terms);
        let mut right = DMatrix::<f64>::zeros(terms, 2);
        for p in points {
            let row = curve.row(p.time, [1.0, 0.0, 0.0, 0.0]);
            let d = p.position - curve.base;
            for i in 0..terms {
                right[(i, 0)] += row[i] * p.weight * d.x;
                right[(i, 1)] += row[i] * p.weight * d.y;
                for j in 0..terms {
                    normal[(i, j)] += row[i] * p.weight * row[j];
                }
            }
        }
        curve.shares = normal.cholesky()?.inverse();
        curve.parts = &curve.shares * right;
        for p in points {
            let d = p.position - curve.sum(p.time, [1.0, 0.0, 0.0, 0.0]).0;
            let product = Cov2 {
                xx: p.weight * d.x * d.x,
                xy: p.weight * d.x * d.y,
                yy: p.weight * d.y * d.y,
            };
            curve.misses = curve.misses + product;
        }
        let known = curve.misses.xx + curve.misses.yy;
        known.is_finite().then_some(curve)
    }

    /// What each coefficient adds to the position and its first three
    /// derivatives, summed with the given weights.
    fn row(&self, time: f64, weights: [f64; 4]) -> DVector<f64> {
        let u = (time - self.middle) / self.half;
        let terms = self.shares.nrows();
        let powers = self.broken.map_or(terms, |(_, by)| terms - by as usize);
        DVector::from_fn(terms, |power, _| {
            if power >= powers {
                // Nothing before the break, then the jump and what it grows by.
                let since = self.broken.map_or(0.0, |(at, _)| time - at);
                return match power - powers {
                    _ if since < 0.0 => 0.0,
                    0 => weights[0],
                    _ => weights[0] * since + weights[1],
                };
            }
            let mut total = 0.0;
            let mut factor = 1.0;
            for (order, weight) in weights.iter().enumerate().take(power + 1) {
                total += weight * factor * u.powi((power - order) as i32);
                factor *= (power - order) as f64 / self.half;
            }
            total
        })
    }

    /// A weighted sum of the position, velocity, acceleration and its rate of
    /// change at one time, and its variance for points of unit scatter.
    pub fn sum(&self, time: f64, weights: [f64; 4]) -> (Point, f64) {
        let row = self.row(time, weights);
        let part = |k: usize| self.parts.column(k).dot(&row);
        let variance = row.dot(&(&self.shares * &row));
        let value = Point::new(part(0), part(1)) + self.base * weights[0];
        (value, variance.max(0.0))
    }

    /// The most that the velocity is likely to change by at the break.
    pub fn largest_kick(&self, noise: f64) -> f64 {
        let last = self.shares.nrows() - 1;
        let kick = Point::new(self.parts[(last, 0)], self.parts[(last, 1)]);
        kick.length() + SURELY * (noise * self.shares[(last, last)]).sqrt()
    }

    /// How much the last thing free to jump at the break did so along a
    /// direction, and the standard uncertainty of that.
    pub fn jump_along(&self, direction: Point, noise: f64) -> (f64, f64) {
        let last = self.shares.nrows() - 1;
        let jump = self.parts[(last, 0)] * direction.x + self.parts[(last, 1)] * direction.y;
        let sigma = (noise * self.shares[(last, last)]).sqrt();
        (jump / direction.length().max(1e-12), sigma)
    }

    /// Points to spare in each coordinate.
    pub fn freedom(&self) -> usize {
        self.freedom
    }

    /// Scatter of the points about the curve, as a multiple of the stated
    /// variances, averaged over directions.
    fn noise(&self) -> f64 {
        (self.misses.xx + self.misses.yy) / (2 * self.freedom) as f64
    }

    pub fn pooled_noise(a: &Self, b: &Self) -> f64 {
        let (n, m) = (a.freedom as f64, b.freedom as f64);
        (a.noise() * n + b.noise() * m) / (n + m)
    }

    /// The scatter in each direction, as a covariance for unit weight.
    pub fn scatter(&self) -> Cov2 {
        let k = (1.0 / self.freedom as f64).sqrt();
        self.misses.through([[k, 0.0], [0.0, k]]) + Cov2::round(LEAST_SCATTER)
    }

    /// Whether the points stray further than noise would take them. The scatter
    /// of `freedom` spare points in two directions itself varies by one part in
    /// the root of `freedom`.
    pub fn is_too_rough(&self, noise: f64) -> bool {
        const DOUBT: f64 = 4.5;
        self.noise() > noise * (1.0 + DOUBT / (self.freedom as f64).sqrt())
    }

    /// Whether the points ask for a curve with one or two more terms than this.
    pub fn needs(&self, richer: &Self, noise: f64, by: Chance) -> bool {
        // Chi-squared with 2 and 4 degrees of freedom.
        let [one, two] = match by {
            Chance::OneIn10 => [4.61, 7.78],
            Chance::OneIn100 => [9.21, 13.28],
            Chance::OneIn1000 => [13.82, 18.47],
        };
        let limit = if self.freedom - richer.freedom == 1 {
            one
        } else {
            two
        };
        let gain = (self.misses.xx + self.misses.yy) - (richer.misses.xx + richer.misses.yy);
        gain > limit * noise
    }
}
