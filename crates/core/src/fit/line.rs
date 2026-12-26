//! A steady velocity.

use super::guess::linear;
use super::shape::{SAME, Sample, Shape, Words};

pub const SHAPE: Shape = Shape {
    name: "Line",
    equation: "x0 + v t",
    parameters: &[("x0", 1, 0), ("v", 1, -1)],
    words: Words {
        name: "Straight line",
        hint: "For a steady velocity",
        equation: "x0 + v t",
        parameters: &["Position at t = 0:", "Velocity"],
        main: 1,
    },
    value: |p, t| p[0] + p[1] * t,
    start: |data, _| linear(data, &[&|_| 1.0, &|t| t]).map(|(c, _)| c),
    moved: |p, s, q, change| {
        q[0] = p[0] - p[1] * s;
        change[(0, 1)] = -s;
    },
    forms: SAME,
    most_points: None,
    sample: Sample {
        parameters: &[0.2, 1.5],
        points: 30,
    },
};
