//! Carry uncertainties from shared inputs to anything worked out from them.
//!
//! Every result is a function of one list of inputs, so an input used twice,
//! such as a mass before and after a collision, cancels where it should.

use crate::geom::{Measured, small_sample_widening};
use nalgebra::DMatrix;

/// Inputs whose errors go together, but not with those of other groups.
struct Group {
    start: usize,
    cov: DMatrix<f64>,
    /// The part of `cov` whose size was judged from scatter, and the number of
    /// spare points that was judged from. The rest was given.
    judged: Option<(DMatrix<f64>, usize)>,
}

#[derive(Default)]
pub struct Inputs {
    values: Vec<f64>,
    groups: Vec<Group>,
}

/// A variance and the spare points behind it.
#[derive(Clone, Copy)]
pub struct Spread {
    pub variance: f64,
    pub freedom: f64,
}

impl Inputs {
    /// Inputs with noise judged from scatter, and a further variance for each.
    pub fn add_group(&mut self, values: &[f64], cov: DMatrix<f64>, freedom: usize, more: &[f64]) {
        let more = DMatrix::from_fn(
            more.len(),
            more.len(),
            |j, k| {
                if j == k { more[j] } else { 0.0 }
            },
        );
        self.push(values, &cov + more, Some((cov, freedom)));
    }

    /// An input with an uncertainty that was given, not judged from scatter.
    pub fn add(&mut self, input: Measured) {
        let variance = input.sigma * input.sigma;
        self.push(&[input.value], DMatrix::from_element(1, 1, variance), None);
    }

    fn push(&mut self, values: &[f64], cov: DMatrix<f64>, judged: Option<(DMatrix<f64>, usize)>) {
        self.groups.push(Group {
            start: self.values.len(),
            cov,
            judged,
        });
        self.values.extend(values);
    }

    /// A result with its uncertainty.
    pub fn carry(&self, f: impl Fn(&[f64]) -> f64) -> Measured {
        let Spread { variance, freedom } = self.spread(&f);
        let widening = if freedom.is_finite() {
            // Rounded down, but not for a stray last digit.
            small_sample_widening((freedom + 1e-6) as usize)
        } else {
            1.0
        };
        Measured::new(f(&self.values), variance.sqrt() * widening)
    }

    /// Variances add over groups. Their freedoms combine by the rule of Welch
    /// (1947) and Satterthwaite (1946).
    pub fn spread(&self, f: impl Fn(&[f64]) -> f64) -> Spread {
        let (mut variance, mut shares) = (0.0, 0.0);
        for group in &self.groups {
            let shape = self.shape(group, &f);
            variance += shape.variance(&group.cov);
            if let Some((cov, freedom)) = &group.judged {
                shares += shape.variance(cov).powi(2) / *freedom as f64;
            }
        }
        let freedom = if shares > 0.0 {
            variance * variance / shares
        } else {
            f64::INFINITY
        };
        Spread { variance, freedom }
    }

    /// How a result changes with the inputs of one group.
    fn shape(&self, group: &Group, f: &impl Fn(&[f64]) -> f64) -> Shape {
        let n = group.cov.nrows();
        let step: Vec<f64> = (0..n).map(|k| group.cov[(k, k)].max(0.0).sqrt()).collect();
        // The result with inputs moved by their own standard deviations.
        let moved = |shifts: &[(usize, f64)]| {
            let mut x = self.values.clone();
            for (k, by) in shifts {
                x[group.start + k] += by * step[*k];
            }
            f(&x)
        };
        let per = |k: usize, change: f64| if step[k] > 0.0 { change / step[k] } else { 0.0 };
        let slope = DMatrix::from_fn(n, 1, |k, _| {
            per(k, (moved(&[(k, 1.0)]) - moved(&[(k, -1.0)])) / 2.0)
        });
        let curve = DMatrix::from_fn(n, n, |j, k| {
            let corner = |a: f64, b: f64| moved(&[(j, a), (k, b)]);
            let change =
                corner(1.0, 1.0) - corner(1.0, -1.0) - corner(-1.0, 1.0) + corner(-1.0, -1.0);
            per(j, per(k, change / 4.0))
        });
        Shape { slope, curve }
    }
}

struct Shape {
    slope: DMatrix<f64>,
    curve: DMatrix<f64>,
}

impl Shape {
    /// Of the result, to second order. The slope of a kinetic energy is nothing at
    /// rest, yet noise still gives an object at rest some, so the curvature counts
    /// both as spread and as a lean away from the truth.
    fn variance(&self, cov: &DMatrix<f64>) -> f64 {
        let bent = &self.curve * cov;
        let straight = (self.slope.transpose() * cov * &self.slope)[(0, 0)];
        let lean = bent.trace() / 2.0;
        (straight + (&bent * &bent).trace() / 2.0 + lean * lean).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shared_input_cancels() {
        let mut inputs = Inputs::default();
        for m in [(2.0, 0.1), (3.0, 0.2), (1.0, 0.05)] {
            inputs.add(Measured::new(m.0, m.1));
        }
        let ratio = inputs.carry(|x| (x[0] * x[2]) / (x[1] * x[2]));
        // By hand: (2/3) sqrt((0.1/2)^2 + (0.2/3)^2).
        assert!((ratio.value - 2.0 / 3.0).abs() < 1e-12);
        assert!((ratio.sigma / 0.055_555 - 1.0).abs() < 0.01, "{ratio:?}");
        assert!(inputs.carry(|x| x[2] - x[2]).sigma < 1e-12);
    }

    #[test]
    fn inputs_that_err_together_are_followed() {
        let mut inputs = Inputs::default();
        let cov = DMatrix::from_row_slice(2, 2, &[4.0, 3.0, 3.0, 9.0]);
        inputs.add_group(&[1.0, 1.0], cov, 1_000_000, &[0.0; 2]);
        // 4 + 9 plus or minus twice 3.
        assert!((inputs.spread(|x| x[0] + x[1]).variance - 19.0).abs() < 1e-9);
        assert!((inputs.spread(|x| x[0] - x[1]).variance - 7.0).abs() < 1e-9);
    }

    #[test]
    fn a_square_at_rest_keeps_an_uncertainty() {
        let mut inputs = Inputs::default();
        inputs.add(Measured::new(0.0, 0.5));
        // x^2 for normal x has mean s^2 and variance 2 s^4.
        let expected = (3.0f64 * 0.5f64.powi(4)).sqrt();
        assert!((inputs.carry(|x| x[0] * x[0]).sigma - expected).abs() < 1e-12);
    }

    #[test]
    fn equal_groups_pool_their_freedom() {
        let mut inputs = Inputs::default();
        for _ in 0..2 {
            inputs.add_group(&[1.0], DMatrix::from_element(1, 1, 1.0), 5, &[0.0]);
        }
        assert!((inputs.spread(|x| x[0] + x[1]).freedom - 10.0).abs() < 1e-9);
        assert!((inputs.spread(|x| x[0]).freedom - 5.0).abs() < 1e-9);
        // An equal variance that is known halves the share in doubt.
        inputs.add_group(&[1.0], DMatrix::from_element(1, 1, 1.0), 5, &[1.0]);
        assert!((inputs.spread(|x| x[2]).freedom - 20.0).abs() < 1e-9);
    }
}
