//! A steady acceleration.

use super::guess::linear;
use super::shape::{SAME, Sample, Shape, Words};

pub const SHAPE: Shape = Shape {
    name: "Parabola",
    equation: "x0 + v0 t + a t^2 / 2",
    parameters: &[("x0", 1, 0), ("v0", 1, -1), ("a", 1, -2)],
    words: Words {
        name: "Parabola",
        hint: "For a steady acceleration",
        equation: "x0 + v0 t + ½ a t²",
        parameters: &["Position at t = 0:", "Velocity at t = 0:", "Acceleration"],
        main: 2,
    },
    value: |p, t| p[0] + p[1] * t + p[2] * t * t / 2.0,
    start: |data, _| linear(data, &[&|_| 1.0, &|t| t, &|t| t * t / 2.0]).map(|(c, _)| c),
    moved: |p, s, q, change| {
        q[0] = p[0] - p[1] * s + p[2] * s * s / 2.0;
        q[1] = p[1] - p[2] * s;
        change[(0, 1)] = -s;
        change[(0, 2)] = s * s / 2.0;
        change[(1, 2)] = -s;
    },
    forms: SAME,
    most_points: None,
    sample: Sample {
        parameters: &[0.2, 4.0, -9.81],
        points: 30,
    },
};
