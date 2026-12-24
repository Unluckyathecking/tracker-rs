//! Noise that neighbouring points of a profile share.

use crate::spectrum::solve::Solved;
use nalgebra::DMatrix;

/// How the misfit of a group splits between noise and the likeness of
/// neighbouring points.
///
/// Reading between pixels, and video compression, make neighbours wrong together.
/// That widens error bars, and a fit bends towards such noise and hides some of
/// it. For left-overs `M e`, where `M` is what the fit takes out of the errors `e`,
/// the expected sum of squares and of neighbouring products follow from traces.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Likeness {
    /// Sum of squares, and twice the sum of neighbouring products.
    squares: f64,
    products: f64,
    /// Traces of `M`, `M L` and `M L M L`, where `L` links neighbours.
    own: f64,
    linked: f64,
    twice: f64,
}

impl Likeness {
    pub fn of(solved: &Solved, places: &[usize]) -> Self {
        let n = places.len();
        let joined = |i: usize| i + 1 < n && places[i + 1] == places[i] + 1;
        let kept =
            DMatrix::identity(n, n) - &solved.slopes * &solved.cov * solved.slopes.transpose();
        let linked = DMatrix::from_fn(n, n, |i, k| {
            let before = if k > 0 && joined(k - 1) {
                kept[(i, k - 1)]
            } else {
                0.0
            };
            let after = if joined(k) { kept[(i, k + 1)] } else { 0.0 };
            before + after
        });
        let left = &solved.left;
        let pairs = (0..n).filter(|i| joined(*i));
        Self {
            squares: solved.chi2,
            products: 2.0 * pairs.map(|i| left[i] * left[i + 1]).sum::<f64>(),
            own: kept.trace(),
            linked: linked.trace(),
            twice: linked.dot(&linked.transpose()),
        }
    }

    /// Correlation of neighbours, judged from every group together. Each counts
    /// in units of its own scatter.
    pub fn correlation(all: &[Self]) -> f64 {
        let mut sum = Self::default();
        for one in all.iter().filter(|one| one.squares > 0.0) {
            let unit = one.squares / one.own;
            sum.squares += one.own;
            sum.products += one.products / unit;
            sum.own += one.own;
            sum.linked += one.linked;
            sum.twice += one.twice;
        }
        let noise = sum.squares * sum.twice - sum.products * sum.linked;
        let shared = sum.products * sum.own - sum.squares * sum.linked;
        if noise > 0.0 {
            (shared / noise).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Standard deviation of the noise as a smooth curve feels it.
    pub fn noise(&self, correlation: f64) -> f64 {
        let hidden = (self.own + correlation * self.linked).max(self.own / 2.0);
        (self.squares / hidden * (1.0 + 2.0 * correlation)).sqrt()
    }
}
