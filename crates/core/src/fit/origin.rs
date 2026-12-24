//! Counting a curve's time from somewhere else.

use super::Model;
use nalgebra::{DMatrix, DVector};

/// The same curve with its `t` counted from `earlier` seconds before, and how each
/// new parameter (rows) changes with each old one. Works on the parameters used
/// inside the solver.
pub fn moved(model: Model, p: &DVector<f64>, earlier: f64) -> (DVector<f64>, DMatrix<f64>) {
    let s = earlier;
    let mut q = p.clone();
    let mut change = DMatrix::identity(p.len(), p.len());
    match model {
        Model::Line => {
            q[0] = p[0] - p[1] * s;
            change[(0, 1)] = -s;
        }
        Model::Parabola => {
            q[0] = p[0] - p[1] * s + p[2] * s * s / 2.0;
            q[1] = p[1] - p[2] * s;
            change[(0, 1)] = -s;
            change[(0, 2)] = s * s / 2.0;
            change[(1, 2)] = -s;
        }
        Model::Sine | Model::DampedSine => {
            q[2] = p[2] - p[3] * s;
            change[(2, 3)] = -s;
        }
        Model::Exponential => {}
    }
    // Size at the new zero of a curve that fades.
    let rate = match model {
        Model::DampedSine => Some(4),
        Model::Exponential => Some(2),
        _ => None,
    };
    if let Some(k) = rate {
        let growth = (p[k] * s).exp();
        q[1] = p[1] * growth;
        change[(1, 1)] = growth;
        change[(1, k)] = p[1] * s * growth;
    }
    (q, change)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_moves_as_worked_out_by_hand() {
        // Ninety points a thirtieth of a second apart, the first at two seconds.
        let times: Vec<f64> = (60..150).map(|i| f64::from(i) / 30.0).collect();
        let since = |t: &f64| t - 2.0;
        let sum = |f: &dyn Fn(f64) -> f64| times.iter().map(since).map(f).sum::<f64>();
        let normal =
            DMatrix::from_row_slice(2, 2, &[90.0, sum(&|t| t), sum(&|t| t), sum(&|t| t * t)]);
        let cov = normal.try_inverse().unwrap();
        let (line, change) = moved(Model::Line, &DVector::from_vec(vec![3.2, 1.5]), 2.0);
        assert!((line[0] - 0.2).abs() < 1e-12 && line[1] == 1.5);
        let cov = &change * cov * change.transpose();
        let mean = times.iter().sum::<f64>() / 90.0;
        let spread: f64 = times.iter().map(|t| (t - mean).powi(2)).sum();
        assert!((cov[(0, 0)] / (1.0 / 90.0 + mean * mean / spread) - 1.0).abs() < 1e-9);
        assert!((cov[(1, 1)] * spread - 1.0).abs() < 1e-9);
    }
}
