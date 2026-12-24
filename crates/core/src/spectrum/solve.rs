//! Least squares for a curve made of shapes added together, such as sines on a
//! slope. How much of each shape there is follows at once from where the shapes
//! are, so only their places and widths need searching for (Golub and Pereyra
//! 1973).

use nalgebra::{Cholesky, DMatrix, DVector, Dyn};

const MOST_STEPS: usize = 50;
/// Shapes are described by numbers of order one, so one size of step suits all.
const NUDGE: f64 = 1e-5;

#[derive(Clone, Debug)]
pub(crate) struct Solved {
    /// How much of each shape there is.
    pub amounts: Vec<f64>,
    /// Where the shapes are, how wide, and so on.
    pub shape: Vec<f64>,
    /// What the curve leaves, in units of each point's uncertainty.
    pub left: DVector<f64>,
    pub chi2: f64,
    /// Slope of each point against `amounts` then `shape`.
    pub slopes: DMatrix<f64>,
    /// Covariance of the same, if the stated uncertainties hold.
    pub cov: DMatrix<f64>,
}

impl Solved {
    /// Uncertainty of a quantity from its slope against each number.
    pub fn sigma(&self, slopes: &[(usize, f64)]) -> f64 {
        let mut variance = 0.0;
        for (i, a) in slopes {
            for (j, b) in slopes {
                variance += a * b * self.cov[(*i, *j)];
            }
        }
        variance.max(0.0).sqrt()
    }
}

/// Fit `values` by the columns that `shapes` makes from a list of numbers. Each
/// row must already be divided by that point's uncertainty. `None` if the points
/// do not pin the curve down.
pub(crate) fn solve(
    values: &DVector<f64>,
    shapes: impl Fn(&[f64]) -> DMatrix<f64>,
    start: Vec<f64>,
) -> Option<Solved> {
    let mut shape = start;
    let mut now = amounts(values, &shapes(&shape))?;
    for _ in 0..MOST_STEPS {
        let slopes = all_slopes(&shapes, &shape, &now.amounts);
        let step = Normal::new(&slopes)?.solve(slopes.tr_mul(&now.left));
        // A long step can jump to another peak.
        let step: Vec<f64> = step
            .iter()
            .skip(now.amounts.len())
            .map(|s| s.clamp(-1.0, 1.0))
            .collect();
        if step.iter().all(|s| s.abs() < 1e-10) {
            break;
        }
        let better = (0..12).find_map(|halvings| {
            let part = 0.5f64.powi(halvings);
            let next: Vec<f64> = shape.iter().zip(&step).map(|(p, s)| p + part * s).collect();
            let fit = amounts(values, &shapes(&next))?;
            (fit.chi2 < now.chi2).then_some((next, fit))
        });
        let Some(better) = better else { break };
        (shape, now) = better;
    }
    let slopes = all_slopes(&shapes, &shape, &now.amounts);
    let cov = Normal::new(&slopes)?.inverse();
    Some(Solved {
        amounts: now.amounts.as_slice().to_vec(),
        shape,
        left: now.left,
        chi2: now.chi2,
        slopes,
        cov,
    })
}

struct Amounts {
    amounts: DVector<f64>,
    left: DVector<f64>,
    chi2: f64,
}

fn amounts(values: &DVector<f64>, columns: &DMatrix<f64>) -> Option<Amounts> {
    let amounts = Normal::new(columns)?.solve(columns.tr_mul(values));
    let left = values - columns * &amounts;
    let chi2 = left.norm_squared();
    chi2.is_finite().then_some(Amounts {
        amounts,
        left,
        chi2,
    })
}

/// Slope of the curve against every amount, then against every shape number.
fn all_slopes(
    shapes: &impl Fn(&[f64]) -> DMatrix<f64>,
    shape: &[f64],
    amounts: &DVector<f64>,
) -> DMatrix<f64> {
    let columns = shapes(shape);
    let count = columns.ncols();
    let mut all = columns.resize_horizontally(count + shape.len(), 0.0);
    for k in 0..shape.len() {
        let curve = |by: f64| {
            let mut moved = shape.to_vec();
            moved[k] += by;
            shapes(&moved) * amounts
        };
        let slope = (curve(NUDGE) - curve(-NUDGE)) / (2.0 * NUDGE);
        all.set_column(count + k, &slope);
    }
    all
}

/// Normal equations with every column scaled to unit length.
struct Normal {
    factors: Cholesky<f64, Dyn>,
    size: DVector<f64>,
}

impl Normal {
    fn new(columns: &DMatrix<f64>) -> Option<Self> {
        let count = columns.ncols();
        let size = DVector::from_fn(count, |k, _| columns.column(k).norm());
        if columns.nrows() < count || size.iter().any(|s| !s.is_finite() || *s <= 0.0) {
            return None;
        }
        let normal = columns.tr_mul(columns);
        let scaled = DMatrix::from_fn(count, count, |i, j| normal[(i, j)] / (size[i] * size[j]));
        let factors = scaled.cholesky()?;
        // Columns that are nearly copies of each other cannot be told apart.
        let distinct = factors.l().diagonal().min() > 1e-6;
        distinct.then_some(Self { factors, size })
    }

    fn solve(&self, right: DVector<f64>) -> DVector<f64> {
        self.factors
            .solve(&right.component_div(&self.size))
            .component_div(&self.size)
    }

    fn inverse(&self) -> DMatrix<f64> {
        let inverse = self.factors.inverse();
        DMatrix::from_fn(self.size.len(), self.size.len(), |i, j| {
            inverse[(i, j)] / (self.size[i] * self.size[j])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_straight_line_matches_the_textbook_formulas() {
        let (x, y) = ([0.0, 1.0, 2.0, 3.0], [1.0, 3.0, 2.0, 5.0]);
        let line = |_: &[f64]| DMatrix::from_fn(4, 2, |i, k| if k == 0 { 1.0 } else { x[i] });
        let found = solve(&DVector::from_row_slice(&y), line, Vec::new()).unwrap();
        // Slope Sxy / Sxx = 5.5 / 5, and its variance 1 / Sxx.
        assert!((found.amounts[1] - 1.1).abs() < 1e-12);
        assert!((found.amounts[0] - 1.1).abs() < 1e-12);
        assert!((found.cov[(1, 1)] - 0.2).abs() < 1e-12);
        assert!((found.sigma(&[(0, 1.0), (1, 1.5)]) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn a_buried_rate_is_found_exactly() {
        let x: Vec<f64> = (0..20).map(|i| f64::from(i) / 10.0).collect();
        let y = DVector::from_iterator(20, x.iter().map(|x| 2.0 + 3.0 * (-1.7 * x).exp()));
        let decay = |p: &[f64]| {
            DMatrix::from_fn(
                20,
                2,
                |i, k| if k == 0 { 1.0 } else { (-p[0] * x[i]).exp() },
            )
        };
        let found = solve(&y, decay, vec![1.0]).unwrap();
        assert!((found.shape[0] - 1.7).abs() < 1e-9);
        assert!((found.amounts[1] - 3.0).abs() < 1e-9);
    }

    #[test]
    fn copies_of_a_column_are_refused() {
        let twice = |_: &[f64]| DMatrix::from_element(5, 2, 1.0);
        assert!(solve(&DVector::from_element(5, 1.0), twice, Vec::new()).is_none());
    }
}
