//! Slowing towards a limit.

use super::guess::linear;
use super::origin::faded;
use super::shape::{SAME, Sample, Shape, Words};
use nalgebra::DVector;

pub const SHAPE: Shape = Shape {
    name: "Exponential",
    equation: "c + A exp(-k t)",
    parameters: &[("c", 1, 0), ("A", 1, 0), ("k", 0, -1)],
    words: Words {
        name: "Exponential",
        hint: "For something that slows towards a limit",
        equation: "c + A exp(−k t)",
        parameters: &["Final position", "Distance to go at t = 0:", "Rate"],
        main: 2,
    },
    value: |p, t| p[0] + p[1] * (-p[2] * t).exp(),
    start: |data, span| {
        (-20..=20)
            .filter(|i| *i != 0)
            .filter_map(|i: i32| {
                let k = f64::from(i.signum()) * 0.1 * 1.3f64.powi(i.abs()) / span;
                let (c, misfit) = linear(data, &[&|_| 1.0, &move |t| (-k * t).exp()])?;
                Some((DVector::from_vec(vec![c[0], c[1], k]), misfit))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(p, _)| p)
    },
    moved: |p, s, q, change| faded(p, 2, s, q, change),
    forms: SAME,
    most_points: None,
    sample: Sample {
        parameters: &[1.0, -0.8, 2.0],
        points: 60,
    },
};
