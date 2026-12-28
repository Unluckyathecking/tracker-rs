//! g from the length and the period of a pendulum.

use super::{Check, Kind, Practical, Seen, Typed, fading};
use crate::fit::Model;
use crate::notation;
use crate::project::Axis;

/// In degrees to each side. The simple formula is then 0.4 % out.
const WIDE: f64 = 10.0;

pub const PRACTICAL: Practical = Practical {
    key: "pendulum",
    name: "Pendulum",
    about: "Get g from the length of a pendulum and the time of one swing.",
    film: &[
        "Let it swing less than 10° to each side, and straight across the picture.",
        "Film five swings or more, there and back. The clip can be slow for this.",
    ],
    length: Some(
        "Draw a line along a known length in the picture. It shows how wide the swing is.",
    ),
    object: "Click the bob, so that it is followed.",
    part: "Keep only the free swings: from after you let go until you stop it or the clip ends. \
        Drag the ends of the strip under the video.",
    curve: "Fit a sine wave to x, the way across. Choose the fading one if the swings get \
        clearly smaller.",
    axis: Axis::X,
    curves: &[Model::Sine, Model::DampedSine],
    reads: "T",
    typed: Some(Typed {
        name: "Length of the pendulum, L",
        symbol: "L",
        kind: Kind::Length,
        example: "82 cm",
        example_half: "2 mm",
        how: "Measure from where the string is held to the middle of the bob.",
    }),
    formula: "4*pi^2*L/T^2",
    equation: "g = 4π² L / T²",
    symbol: "g",
    unit: "m s⁻²",
    example: "9.81",
    how: "The sine wave gives the period T, the time there and back. For small swings \
        T = 2π √(L / g), so g = 4π² L / T². This takes the string as light and the bob as small.",
    check,
};

/// How much larger g is than the simple formula says, as a fraction, for a swing that goes out
/// to this angle in radians.
///
/// The true period is the simple one divided by the arithmetic-geometric mean of 1 and
/// cos(angle / 2), which is Gauss's way to work out the exact integral.
fn short(angle: f64) -> f64 {
    let (mut a, mut b) = (1.0, (angle / 2.0).cos());
    for _ in 0..6 {
        (a, b) = (f64::midpoint(a, b), (a * b).sqrt());
    }
    a.powi(-2) - 1.0
}

fn check(seen: &Seen<'_>) -> Check {
    let fades = fading(seen.fit);
    let alone = |remark: String| Check {
        short: fades,
        is_unsure: true,
        cause: "The swing dies away fast.",
        remarks: vec![remark],
    };
    let (Some(reach), Some(length)) = (seen.reach, seen.typed) else {
        return alone(format!(
            "Without a known length in the picture nobody can tell how wide the swing is. The \
             formula holds only for swings of less than {} to each side.",
            notation::degrees(WIDE, 0)
        ));
    };
    let sine = reach / length;
    if sine >= 1.0 {
        return alone(
            "The swing is wider than the pendulum is long, which cannot be. Check L and the known \
             length in the picture."
                .into(),
        );
    }
    let angle = sine.asin();
    let degrees = angle.to_degrees();
    let is_wide = degrees > WIDE;
    Check {
        short: (1.0 + short(angle)) * (1.0 + fades) - 1.0,
        is_unsure: false,
        cause: "The formula is for very small swings that do not die away.",
        remarks: is_wide
            .then(|| {
                format!(
                    "The swing goes out to {} on each side. That is too wide for the \
                     simple formula. Film one of less than {}.",
                    notation::degrees(degrees, 0),
                    notation::degrees(WIDE, 0)
                )
            })
            .into_iter()
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against the usual series, 1 + angle² / 16 + 11 angle⁴ / 3072 for the period.
    #[test]
    fn a_wide_swing_takes_longer_by_the_known_amount() {
        assert_eq!(short(0.0), 0.0);
        for degrees in [5.0_f64, 10.0, 20.0, 30.0] {
            let angle = degrees.to_radians();
            let period = 1.0 + angle.powi(2) / 16.0 + 11.0 * angle.powi(4) / 3072.0;
            assert!(
                (short(angle) - (period.powi(2) - 1.0)).abs() < 2e-5,
                "{degrees}"
            );
        }
    }
}
