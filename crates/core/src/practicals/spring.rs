//! The spring constant from a mass that goes up and down.

use super::{Check, Kind, Practical, Seen, Typed, fading};
use crate::fit::Model;
use crate::project::Axis;

pub const PRACTICAL: Practical = Practical {
    key: "spring",
    name: "Mass on a spring",
    about: "Get the spring constant from the mass and the time of one bounce.",
    film: &[
        "Pull it straight down and let go, so that it does not swing sideways.",
        "Film five bounces or more. The spring must stay stretched all the time.",
    ],
    length: None,
    object: "Click the mass, so that it is followed.",
    part: "Keep only the free bounces: from after you let go until you stop it or the clip \
        ends. Drag the ends of the strip under the video.",
    curve: "Fit a sine wave to the height y. Choose the fading one if the bounces get clearly \
        smaller.",
    axis: Axis::Y,
    curves: &[Model::Sine, Model::DampedSine],
    reads: "T",
    typed: Some(Typed {
        name: "Mass on the spring, m",
        symbol: "m",
        kind: Kind::Mass,
        example: "200 g",
        example_half: "1 g",
        how: "Weigh everything that hangs on the spring. The spring moves too: if it is not \
            light, add a third of its own mass.",
    }),
    formula: "4*pi^2*m/T^2",
    equation: "k = 4π² m / T²",
    symbol: "k",
    unit: "N m⁻¹",
    example: "25",
    how: "The sine wave gives the period T, the time down and up again. T = 2π √(m / k), so \
        k = 4π² m / T². It needs no known length, because only times are read from the video.",
    check,
};

fn check(seen: &Seen<'_>) -> Check {
    Check {
        short: fading(seen.fit),
        cause: "The bounces die away fast.",
        remarks: Vec::new(),
    }
}
