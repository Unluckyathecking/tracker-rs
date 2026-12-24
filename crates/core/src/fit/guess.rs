//! Starting points for the solver.
//!
//! Only the frequency and decay rate are hard to guess, so try many of each and
//! solve for the rest directly.

use super::{Datum, Model};
use nalgebra::{DMatrix, DVector, Matrix3, Vector3};
use std::f64::consts::TAU;

/// Times must count from the first point.
pub fn start(model: Model, data: &[Datum]) -> Option<DVector<f64>> {
    let span = data.iter().map(|d| d.time).fold(0.0, f64::max);
    if intervals(data).is_empty() {
        return None;
    }
    match model {
        Model::Line => linear(data, &[&|_| 1.0, &|t| t]).map(|(c, _)| c),
        Model::Parabola => linear(data, &[&|_| 1.0, &|t| t, &|t| t * t / 2.0]).map(|(c, _)| c),
        Model::Sine => wave(data, span).map(|w| w.parameters(4)),
        Model::DampedSine => damped_wave(data, span).map(|w| w.parameters(5)),
        Model::Exponential => (-20..=20)
            .filter(|i| *i != 0)
            .filter_map(|i: i32| {
                let k = f64::from(i.signum()) * 0.1 * 1.3f64.powi(i.abs()) / span;
                let (c, misfit) = linear(data, &[&|_| 1.0, &move |t| (-k * t).exp()])?;
                Some((DVector::from_vec(vec![c[0], c[1], k]), misfit))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p),
    }
}

/// Best linear mix of the given shapes, and its misfit.
fn linear(data: &[Datum], shapes: &[&dyn Fn(f64) -> f64]) -> Option<(DVector<f64>, f64)> {
    let a = DMatrix::from_fn(data.len(), shapes.len(), |i, j| {
        shapes[j](data[i].time) / data[i].sigma
    });
    let b = DVector::from_fn(data.len(), |i, _| data[i].value / data[i].sigma);
    let c = (a.transpose() * &a)
        .cholesky()?
        .solve(&(a.transpose() * &b));
    let misfit = (&a * &c - b).norm_squared();
    misfit.is_finite().then_some((c, misfit))
}

/// The best offset, sine and cosine parts for one frequency and decay rate.
#[derive(Clone, Copy)]
struct Wave {
    parts: Vector3<f64>,
    frequency: f64,
    decay: f64,
    /// Fall in the sum of squares compared with no curve at all.
    explained: f64,
}

impl Wave {
    fn at(data: &[Datum], frequency: f64, decay: f64) -> Option<Self> {
        let row = |d: &Datum| {
            let (sin, cos) = (frequency * d.time).sin_cos();
            let fade = (-decay * d.time).exp();
            [1.0, fade * sin, fade * cos, d.value].map(|x| x / d.sigma)
        };
        Self::from_rows(data.iter().map(row), frequency, decay)
    }

    /// Each row is one, the faded sine and cosine, and the value, all divided by the
    /// uncertainty of the point.
    fn from_rows(rows: impl Iterator<Item = [f64; 4]>, frequency: f64, decay: f64) -> Option<Self> {
        // Written out, because a long clip comes here with every one of its points for
        // each of thousands of frequencies.
        let ([mut n, mut s, mut c], [mut ss, mut sc, mut cc]) = ([0.0; 3], [0.0; 3]);
        let [mut v, mut vs, mut vc] = [0.0; 3];
        for [one, sin, cos, value] in rows {
            n += one * one;
            s += one * sin;
            c += one * cos;
            ss += sin * sin;
            sc += sin * cos;
            cc += cos * cos;
            v += one * value;
            vs += sin * value;
            vc += cos * value;
        }
        let normal = Matrix3::new(n, s, c, s, ss, sc, c, sc, cc);
        let right = Vector3::new(v, vs, vc);
        let parts = normal.cholesky()?.solve(&right);
        let explained = parts.dot(&right);
        explained.is_finite().then_some(Self {
            parts,
            frequency,
            decay,
            explained,
        })
    }

    /// In the order the solver uses.
    fn parameters(self, count: usize) -> DVector<f64> {
        let [offset, sin, cos] = self.parts.into();
        let all = [
            offset,
            sin.hypot(cos),
            cos.atan2(sin),
            self.frequency,
            self.decay,
        ];
        DVector::from_row_slice(&all[..count])
    }
}

fn best(waves: impl Iterator<Item = Wave>) -> Option<Wave> {
    waves.max_by(|a, b| a.explained.total_cmp(&b.explained))
}

/// Step between frequencies tried, in turns over the clip. A quarter turn suits
/// points without gaps. Gaps make the misfit swing faster with frequency, so
/// step in proportion to the time actually covered.
fn turn_step(data: &[Datum], span: f64) -> f64 {
    let gaps = intervals(data);
    0.25 * gaps.len() as f64 * gaps[gaps.len() / 2] / span
}

fn usual_interval(data: &[Datum]) -> f64 {
    let gaps = intervals(data);
    gaps[gaps.len() / 2]
}

/// Times from one point to the next, shortest first. Points at the same time have
/// none between them.
fn intervals(data: &[Datum]) -> Vec<f64> {
    let gaps = data.windows(2).map(|w| w[1].time - w[0].time);
    let mut gaps: Vec<f64> = gaps.filter(|gap| *gap > 0.0).collect();
    gaps.sort_by(f64::total_cmp);
    gaps
}

/// From a third of a turn in the whole clip up to three points a turn.
fn wave(data: &[Datum], span: f64) -> Option<Wave> {
    let step = turn_step(data, span);
    let top = (span / (3.0 * usual_interval(data))).max(1.0);
    let steps = (top / step).min(1e5) as usize;
    let frequency = |turns: f64| TAU * turns / span;
    // Turning each point on by the same angle from one frequency to the next is much
    // quicker than working out its sine afresh.
    let turns: Vec<(f64, f64)> = data
        .iter()
        .map(|d| (frequency(step) * d.time).sin_cos())
        .collect();
    let mut rows: Vec<[f64; 4]> = data
        .iter()
        .map(|d| [1.0, 0.0, 1.0, d.value].map(|x| x / d.sigma))
        .collect();
    let sweep = (1..=steps).filter_map(|i| {
        let turned = rows.iter_mut().zip(&turns).map(|(row, (by_sin, by_cos))| {
            let [one, sin, cos, value] = *row;
            *row = [
                one,
                sin * by_cos + cos * by_sin,
                cos * by_cos - sin * by_sin,
                value,
            ];
            *row
        });
        Wave::from_rows(turned, frequency(i as f64 * step), 0.0)
    });
    let slowest = Wave::at(data, frequency(0.33), 0.0);
    best(slowest.into_iter().chain(sweep))
}

/// Fading barely moves the best frequency, so search about the plain one.
fn damped_wave(data: &[Datum], span: f64) -> Option<Wave> {
    let plain = wave(data, span)?;
    let step = turn_step(data, span);
    let near = (-12..=12)
        .map(|i| plain.frequency + TAU * f64::from(i) * step / span)
        .filter(|w| *w > 0.0);
    let rates = [0.1, 0.5, 1.0, 2.0, 4.0, 8.0].map(|k| k / span);
    best(
        near.flat_map(|w| rates.map(|k| (w, k)))
            .filter_map(|(w, k)| Wave::at(data, w, k)),
    )
}
