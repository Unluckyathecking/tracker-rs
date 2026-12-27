//! g from something that falls.

use super::{Check, Practical, Seen};
use crate::fit::Model;
use crate::project::Axis;

/// Axes turned by less than this, in radians, make g less than a thousandth too small.
const TURNED: f64 = 0.04;

pub const PRACTICAL: Practical = Practical {
    key: "free fall",
    name: "g by free fall",
    about: "Drop something and get g from how its height changes.",
    film: &[
        "Drop something small and heavy, such as a steel ball. Air slows light things down.",
        "Film with 120 frames a second or more if you can. A falling ball is soon a blur.",
    ],
    length: Some("Draw a line along the ruler in the picture and type how long it is."),
    object: "Click the thing that falls, so that it is followed. Mark it by hand where it gets \
        lost.",
    part: "Keep only the fall: from just after you let go to just before it lands. Drag the \
        ends of the strip under the video.",
    curve: "Fit a parabola to the height y. Its bend is the acceleration.",
    axis: Axis::Y,
    curves: &[Model::Parabola],
    reads: "a",
    typed: None,
    formula: "-a",
    equation: "g = −a",
    symbol: "g",
    unit: "m s⁻²",
    example: "9.81",
    how: "The parabola through y gives the acceleration a. It is negative because y points up \
        and the fall is down, so g = −a. This takes the air as doing nothing.",
    check,
};

fn check(seen: &Seen<'_>) -> Check {
    let is_turned = seen.turned.abs() > TURNED;
    Check {
        remarks: is_turned
            .then(|| {
                format!(
                    "The axes are turned by {:.0}°. This is g only if y is straight up.",
                    seen.turned.to_degrees()
                )
            })
            .into_iter()
            .collect(),
        ..Check::default()
    }
}
