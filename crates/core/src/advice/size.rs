//! An object that comes out at an impossible size.

use super::motion::{Motion, median};
use super::{Fix, Note};
use crate::analysis::Analysis;
use crate::kinematics::Vector;

/// Metres.
const HUGE: f64 = 10.0;
const BIG: f64 = 1.0;
const TINY: f64 = 0.002;

/// Metres a second squared that nothing big keeps up. This is ten times what
/// something falling has.
const VIOLENT: f64 = 100.0;

/// Metres a second, faster than any car or train.
const FAST: f64 = 100.0;

pub fn note(analysis: &Analysis, motion: &Motion) -> Option<Note> {
    let metres = motion.metres?;
    let width = motion.width * metres;
    let fastest = motion.speeds.iter().fold(0.0, |a: f64, b| a.max(*b));
    let wild = fastest * metres > FAST || usual_acceleration(analysis) * metres > VIOLENT;
    let huge = width > HUGE || (width > BIG && wild);
    // Whoever works in mm may well be measuring something tiny.
    let tiny = width > 0.0 && width < TINY && metres > 0.005;
    (huge || tiny).then(|| Note {
        text: format!(
            "The object comes out {} wide. If that is wrong, check the length of the scale and \
             its unit.",
            told(width)
        ),
        frame: None,
        fix: Fix::CheckScale,
    })
}

/// The middle one, counting any that could be noise as nothing.
fn usual_acceleration(analysis: &Analysis) -> f64 {
    let size = |a: Vector| {
        let a = a.magnitude();
        if a.value > 3.0 * a.sigma {
            a.value
        } else {
            0.0
        }
    };
    let rows = analysis.rows.iter();
    let mut all: Vec<f64> = rows
        .filter_map(|r| r.state.acceleration.map(size))
        .collect();
    median(&mut all)
}

/// To one or two digits.
fn told(width: f64) -> String {
    let (value, unit) = match width {
        w if w >= 1.0 => (w, "m"),
        w if w >= 1e-3 => (w * 1e3, "mm"),
        w => (w * 1e6, "µm"),
    };
    if value < 9.95 {
        format!("{value:.1} {unit}")
    } else {
        format!("{value:.0} {unit}")
    }
}
