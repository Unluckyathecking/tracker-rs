//! How far motion blur can draw a followed place along the streak.
//!
//! The faster an object moves, the longer the streak it leaves in a picture, and the circle
//! can slide along it. In a fall this grows with time as the fall itself does. A curve takes
//! it for part of the motion, so the scatter of the points does not show it.

use super::runs;
use crate::calibration::Mapping;
use crate::geom::Point;

/// One standard error of a place, over the radius, for an object that moves one radius from
/// picture to picture. Blur of length `L` adds `L² / 24` times its second derivative to a
/// picture, so the best match moves by an amount that goes with `L²` over the size.
///
/// Measured on 1,623 runs in made-up falls, from how far their places were off and not from
/// what `g` came out as: the median size over 0.6745. The shutter was open for 0.3 to 0.6 of
/// the time between pictures. If it is open for longer, this is too small.
const DRAWN: f64 = 0.0035;

/// Share of the time between pictures for which the shutter is taken to be open.
const SHUTTER: f64 = 0.5;

/// What motion blur does to a place. Nothing, for one that was not followed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Smear {
    /// One standard error in real units, along the motion. All places in a run go the same
    /// way together.
    pub drift: Point,
    /// Whether the streak is longer than the object, so that its middle looks the same all
    /// along.
    pub is_long: bool,
}

/// For each place in a run.
pub(super) fn smears(run: &[runs::Point], mapping: &Mapping) -> Vec<Smear> {
    let smear = |i: usize| {
        let (before, after) = (&run[i.saturating_sub(1)], &run[(i + 1).min(run.len() - 1)]);
        let pictures = after.frame.abs_diff(before.frame).max(1) as f64;
        let place = run[i].mark.pixel;
        // In radii.
        let moved =
            (after.mark.pixel - before.mark.pixel) * (pictures * run[i].mark.radius).recip();
        let alike = alike(moved.length());
        let off = (DRAWN * moved.length().powi(2)).hypot(alike / 12f64.sqrt());
        let along = moved * (off / moved.length().max(f64::MIN_POSITIVE));
        Smear {
            drift: mapping.to_world(place + along * run[i].mark.radius) - mapping.to_world(place),
            is_long: alike > 0.0,
        }
    };
    (0..run.len()).map(smear).collect()
}

/// How far the place can be anywhere along the middle of a streak, for an object that moves
/// this far from picture to picture. Both in radii.
fn alike(moved: f64) -> f64 {
    (SHUTTER * moved - 2.0).max(0.0)
}
