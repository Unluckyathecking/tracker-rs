//! Counting a curve's time from somewhere else.

use super::Model;
use nalgebra::{DMatrix, DVector};

/// The same curve with its `t` counted from `earlier` seconds before, and how each
/// new parameter (rows) changes with each old one. Works on the parameters used
/// inside the solver.
pub fn moved(model: Model, p: &DVector<f64>, earlier: f64) -> (DVector<f64>, DMatrix<f64>) {
    let mut q = p.clone();
    let mut change = DMatrix::identity(p.len(), p.len());
    (model.shape().moved)(p, earlier, &mut q, &mut change);
    (q, change)
}

/// For a curve that fades: its size, the parameter at 1, at the new zero. `rate` is the
/// place of the parameter that says how fast it fades.
pub fn faded(
    p: &DVector<f64>,
    rate: usize,
    earlier: f64,
    q: &mut DVector<f64>,
    change: &mut DMatrix<f64>,
) {
    let growth = (p[rate] * earlier).exp();
    q[1] = p[1] * growth;
    change[(1, 1)] = growth;
    change[(1, rate)] = p[1] * earlier * growth;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_curve_stays_where_it_is_when_its_time_counts_from_elsewhere() {
        for model in Model::ALL {
            let mut p = model.sample().parameters.to_vec();
            (model.shape().forms.to_solver)(&mut p);
            let p = DVector::from_vec(p);
            for earlier in [-0.4, 0.7] {
                let (q, change) = moved(model, &p, earlier);
                for t in [0.0, 0.3, 1.1] {
                    let [old, new] =
                        [(&p, t), (&q, t + earlier)].map(|(p, t)| model.inner(p.as_slice(), t));
                    assert!((old - new).abs() < 1e-12, "{model:?} {t}: {old} {new}");
                }
                for k in 0..p.len() {
                    let by = |h: f64| {
                        let mut p = p.clone();
                        p[k] += h;
                        moved(model, &p, earlier).0
                    };
                    let slopes = (by(1e-5) - by(-1e-5)) / 2e-5;
                    let miss = (slopes - change.column(k)).amax();
                    assert!(miss < 1e-7, "{model:?} {k}: {miss}");
                }
            }
        }
    }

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
