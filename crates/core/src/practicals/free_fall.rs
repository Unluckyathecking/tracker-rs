//! g from something that falls.

use super::{Check, Practical, Seen};
use crate::fit::Model;
use crate::notation::degrees;
use crate::project::Axis;

/// Axes turned by less than this, in radians, make g less than a thousandth too small.
const TURNED: f64 = 0.04;

/// Turned further than this, the axes are not meant to stand upright at all.
const FAR: f64 = 1.0;

/// Nothing in the picture shows it, and on a slope the angle of the axes is 0 too.
const ALONG_RECTANGLE: &str = "The axes run along the rectangle. This is g only if its height \
    is straight up.";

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
    let turned = seen.turned.abs();
    let (is_turned, is_far) = (turned > TURNED, turned > FAR);
    Check {
        // It is that much only if the camera stood upright. Axes that make up for one that
        // did not are right, and nothing here can tell.
        short: if is_far {
            0.0
        } else {
            1.0 / turned.cos() - 1.0
        },
        is_unsure: is_far,
        cause: "The axes are turned, and y may not be straight up.",
        remarks: if is_turned {
            vec![format!(
                "The axes are turned by {}. This is g only if y is straight up.",
                degrees(seen.turned.to_degrees(), 0)
            )]
        } else if seen.along_rectangle {
            vec![ALONG_RECTANGLE.into()]
        } else {
            Vec::new()
        },
    }
}
