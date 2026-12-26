//! A swing that dies away. It is a sine wave whose solver also has the rate of fading in
//! place of the fading time.

use super::Datum;
use super::guess::{Wave, best, turn_step, wave};
use super::origin::faded;
use super::shape::{Forms, Sample, Shape, Words};
use super::sine;
use std::f64::consts::TAU;

pub const SHAPE: Shape = Shape {
    name: "Damped sine",
    equation: "c + A exp(-t / tau) sin(2 pi t / T + p)",
    parameters: &[
        ("c", 1, 0),
        ("A", 1, 0),
        ("p", 0, 0),
        ("T", 0, 1),
        ("tau", 0, 1),
    ],
    words: Words {
        name: "Fading sine wave",
        hint: "For a swing that dies away",
        equation: "c + A exp(−t / τ) sin(2π t / T + p)",
        parameters: &[
            "Middle",
            "Amplitude at t = 0:",
            "Phase",
            "Period",
            "Fading time",
        ],
        main: 3,
    },
    value: |p, t| p[0] + p[1] * (-p[4] * t).exp() * (p[3] * t + p[2]).sin(),
    start: |data, span| damped_wave(data, span).map(|w| w.parameters(5)),
    moved: |p, s, q, change| {
        (sine::SHAPE.moved)(p, s, q, change);
        faded(p, 4, s, q, change);
    },
    forms: Forms {
        to_solver: |p| {
            (sine::SHAPE.forms.to_solver)(p);
            p[4] = 1.0 / p[4];
        },
        to_shown: |p| {
            (sine::SHAPE.forms.to_shown)(p);
            p[4] = sine::inverted(p[4], 1.0);
        },
    },
    most_points: sine::SHAPE.most_points,
    sample: Sample {
        parameters: &[0.1, 0.3, 1.0, 0.8, 2.5],
        points: 120,
    },
};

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
