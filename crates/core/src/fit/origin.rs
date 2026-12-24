//! Counting a curve's time from somewhere else.

use super::Model;
use nalgebra::{DMatrix, DVector};

/// The same curve with its `t` counted from `earlier` seconds before, and what that
/// does to the uncertainties. Works on the parameters used inside the solver.
pub fn moved(
    model: Model,
    p: &DVector<f64>,
    cov: &DMatrix<f64>,
    earlier: f64,
) -> (DVector<f64>, DMatrix<f64>) {
    if earlier == 0.0 {
        return (p.clone(), cov.clone());
    }
    let s = earlier;
    let mut q = p.clone();
    // How each new parameter changes with each old one.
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
        Model::Cubic => {
            q[0] = p[0] - p[1] * s + p[2] * s * s / 2.0 - p[3] * s.powi(3) / 6.0;
            q[1] = p[1] - p[2] * s + p[3] * s * s / 2.0;
            q[2] = p[2] - p[3] * s;
            change[(0, 1)] = -s;
            change[(0, 2)] = s * s / 2.0;
            change[(0, 3)] = -s.powi(3) / 6.0;
            change[(1, 2)] = -s;
            change[(1, 3)] = s * s / 2.0;
            change[(2, 3)] = -s;
        }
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
    let cov = &change * cov * change.transpose();
    (q, cov)
}
