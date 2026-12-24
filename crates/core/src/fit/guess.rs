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
        Model::Cubic => linear(
            data,
            &[&|_| 1.0, &|t| t, &|t| t * t / 2.0, &|t| t.powi(3) / 6.0],
        )
        .map(|(c, _)| c),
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
        let (mut normal, mut right) = (Matrix3::zeros(), Vector3::zeros());
        for d in data {
            let (sin, cos) = (frequency * d.time).sin_cos();
            let fade = (-decay * d.time).exp();
            let row = Vector3::new(1.0, fade * sin, fade * cos) / d.sigma;
            normal += row * row.transpose();
            right += row * (d.value / d.sigma);
        }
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
    let turns = std::iter::once(0.33).chain((1..=steps).map(|i| i as f64 * step));
    best(turns.filter_map(|n| Wave::at(data, TAU * n / span, 0.0)))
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
