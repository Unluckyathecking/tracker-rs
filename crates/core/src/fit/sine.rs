//! A steady swing. The solver has the angular frequency in place of the period.

use super::guess::{MOST_FOR_A_PERIOD, wave};
use super::shape::{Forms, Sample, Shape, Words};
use crate::geom::Measured;
use std::f64::consts::TAU;

pub const SHAPE: Shape = Shape {
    name: "Sine",
    equation: "c + A sin(2 pi t / T + p)",
    parameters: &[("c", 1, 0), ("A", 1, 0), ("p", 0, 0), ("T", 0, 1)],
    words: Words {
        name: "Sine wave",
        hint: "For something that swings or bounces on a spring",
        equation: "c + A sin(2π t / T + p)",
        parameters: &["Middle", "Amplitude", "Phase", "Period"],
        main: 3,
    },
    value: |p, t| p[0] + p[1] * (p[3] * t + p[2]).sin(),
    start: |data, span| wave(data, span).map(|w| w.parameters(4)),
    moved: |p, s, q, change| {
        q[2] = p[2] - p[3] * s;
        change[(2, 3)] = -s;
    },
    forms: Forms {
        to_solver: |p| p[3] = TAU / p[3],
        to_shown: tidy,
    },
    most_points: Some(MOST_FOR_A_PERIOD),
    sample: Sample {
        parameters: &[0.1, 0.3, 1.0, 1.4],
        points: 90,
    },
};

/// Turn the frequency into a period, and keep amplitude positive and phase in one turn.
fn tidy(p: &mut [Measured]) {
    if p[1].value < 0.0 {
        p[1].value = -p[1].value;
        p[2].value += TAU / 2.0;
    }
    p[2].value = p[2].value.rem_euclid(TAU);
    p[3] = inverted(p[3], TAU);
}

/// `top` divided by a value.
pub fn inverted(m: Measured, top: f64) -> Measured {
    Measured::new(top / m.value, (top * m.sigma / (m.value * m.value)).abs())
}
