//! Quartics through short stretches of a track.

use super::{Datum, median};
use nalgebra::{SMatrix, SVector};

/// Constant to fourth power.
pub(super) const POWERS: usize = 5;

/// A quartic through some neighbouring points.
pub(super) struct Stretch {
    pub(super) middle: f64,
    /// Half of the time it lasts.
    pub(super) half: f64,
    /// Coefficients of the third and fourth powers of the time from the middle.
    pub(super) bend: [f64; 2],
    /// Each point's share in them.
    pub(super) shares: Vec<[f64; 2]>,
    /// Sum of the squares of what is left over, in stated uncertainties.
    pub(super) own: f64,
    /// Sum of the products of neighbours.
    pub(super) together: f64,
}

pub(super) fn cut(run: &[Datum], length: usize) -> Vec<Stretch> {
    let stretches: Option<Vec<Stretch>> = run.windows(length).map(Stretch::new).collect();
    stretches.unwrap_or_default()
}

/// Half of the time that stretches of some length last if they hold no gap. In a short run
/// most of them can hold one, so this is at most twice what the usual step gives. Frames
/// that are only uneven, or often lost, stay below that.
pub(super) fn usual_half<'a>(
    stretches: impl Iterator<Item = &'a Stretch>,
    length: usize,
    step: f64,
) -> f64 {
    median(stretches.map(|s| s.half).collect()).min(step * length.saturating_sub(1) as f64)
}

impl Stretch {
    fn new(points: &[Datum]) -> Option<Self> {
        let (first, last) = (points.first()?, points.last()?);
        let (middle, half) = (
            (first.time + last.time) / 2.0,
            (last.time - first.time) / 2.0,
        );
        let shares = shares::<POWERS>(points, middle, half)?;
        let above = |p: &Datum| p.value - first.value;
        let curve = shares
            .iter()
            .zip(points)
            .fold(SVector::<f64, POWERS>::zeros(), |sum, (share, p)| {
                sum + share * above(p)
            });
        let left: Vec<f64> = points
            .iter()
            .map(|p| (above(p) - powers::<POWERS>((p.time - middle) / half).dot(&curve)) / p.sigma)
            .collect();
        let real = |c: &SVector<f64, POWERS>| [c[3] / half.powi(3), c[4] / half.powi(4)];
        Some(Self {
            middle,
            half,
            bend: real(&curve),
            shares: shares.iter().map(real).collect(),
            own: left.iter().map(|r| r * r).sum(),
            together: left.windows(2).map(|r| r[0] * r[1]).sum(),
        })
    }

    /// Whether it reaches across no gap, where it would say little about either side.
    pub(super) fn is_whole(&self, usual: f64) -> bool {
        self.half <= 1.5 * usual
    }

    /// Sum of squares for each point to spare.
    pub(super) fn misfit(&self) -> f64 {
        self.own / (self.shares.len() - POWERS) as f64
    }
}

pub(super) fn powers<const N: usize>(u: f64) -> SVector<f64, N> {
    let mut power = 1.0;
    SVector::from_fn(|_, _| {
        let now = power;
        power *= u;
        now
    })
}

/// Each point's share in the coefficients of the polynomial that fits them best, in
/// powers of the time from `middle` over `unit`.
pub(super) fn shares<const N: usize>(
    points: &[Datum],
    middle: f64,
    unit: f64,
) -> Option<Vec<SVector<f64, N>>> {
    if points.len() < N || unit <= 0.0 {
        return None;
    }
    // Only their ratios matter, and squares of tiny lengths would be lost.
    let typical = points[0].sigma;
    let mut sums = [0.0; 2 * POWERS - 1];
    for p in points {
        let u = (p.time - middle) / unit;
        let mut term = (typical / p.sigma).powi(2);
        for sum in &mut sums[..2 * N - 1] {
            *sum += term;
            term *= u;
        }
    }
    let inverse = SMatrix::<f64, N, N>::from_fn(|i, j| sums[i + j]).try_inverse()?;
    let share = |p: &Datum| {
        let row = powers::<N>((p.time - middle) / unit);
        inverse * row * (typical / p.sigma).powi(2)
    };
    Some(points.iter().map(share).collect())
}
