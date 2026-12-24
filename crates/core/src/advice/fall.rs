//! Free fall that comes out at an odd size or in an odd direction.
//!
//! Whether something fell freely is judged by the shape of its path alone, never by
//! the size of its acceleration. A weight on a pulley moves the same way, so the size
//! decides only what to ask about. The user is not told what it was compared with.

use super::motion::{Curve, Motion, stretches};
use super::{Fix, Note};
use crate::geom::Point;
use crate::project::Project;

/// In metres and seconds.
const G: f64 = 9.81;

/// How far a measured g can be from the real one with nothing wrong but a rough
/// scale, as a fraction.
const ROUGH: f64 = 0.1;

/// The same for telling one camera speed from another.
const CLOSE: f64 = 0.05;

/// Speeds at which cameras film slow motion, in frames a second.
const SPEEDS: [f64; 7] = [50.0, 60.0, 100.0, 120.0, 240.0, 480.0, 960.0];

/// Widths that something filmed in a school is likely to have, in metres.
const LIKELY: std::ops::RangeInclusive<f64> = 0.004..=1.0;

/// Radians from straight down that could be a falling object with the camera held
/// badly. More is a ramp.
const DOWN: f64 = 0.35;

/// A camera held by hand is often this far from level, in radians.
const LEVEL: f64 = 0.05;

/// Fastest fall of a table tennis ball in metres a second. Air holds back
/// anything heavier less.
const LIGHT: f64 = 9.0;

/// A constant acceleration down the picture.
struct Fall {
    /// In metres, along the project's axes.
    acceleration: Point,
    /// Of the acceleration along one axis.
    sigma: f64,
    /// Half way through.
    velocity: Point,
}

/// The fall that takes up most of the motion, if one does.
fn falling(project: &Project, motion: &Motion) -> Option<Fall> {
    /// Depth of the curve compared with how far a point can be off it. An object that
    /// is held still bends down by chance, but not by this much.
    const DEEP: f64 = 10.0;
    const LEAST: usize = 6;
    let metres = motion.metres?;
    let tilt = project.calibration.angle;
    let spots = &motion.spots;
    let curves = stretches(spots, true, motion.reach, LEAST);
    let falls = curves.into_iter().filter_map(|range| {
        let part = &spots[range.clone()];
        let curve = Curve::through(part, true)?;
        let seen = curve.bend.rotated(tilt);
        let time = part[part.len() - 1].time - part[0].time;
        let deep = curve.bend.length() * time * time / 8.0 > DEEP * motion.reach;
        let down = seen.x.atan2(-seen.y).abs() < DOWN;
        (deep && down).then_some((range, curve))
    });
    let falls: Vec<_> = falls.collect();
    let (_, best) = falls.iter().max_by_key(|(range, _)| range.len())?;
    if !fills_the_motion(motion, &falls, best) {
        return None;
    }
    Some(Fall {
        acceleration: best.bend * metres,
        // `reach` is several times the scatter, so this errs on the safe side.
        sigma: best.loose * motion.reach * metres,
        velocity: best.speed * metres,
    })
}

/// Whether falls like the best make up most of the time that the object moves. The
/// top of an oscillation looks like a fall, but it bends up for as long as down.
fn fills_the_motion(
    motion: &Motion,
    falls: &[(std::ops::Range<usize>, Curve)],
    best: &Curve,
) -> bool {
    const MOVING: f64 = 0.05;
    const MOST: f64 = 0.6;
    let alike = |curve: &Curve| (curve.bend - best.bend).length() < 0.1 * best.bend.length();
    let fastest = motion.speeds.iter().fold(0.0, |a: f64, b| a.max(*b));
    let moving = |k: &usize| motion.speeds[*k] > MOVING * fastest;
    let in_fall = |k: &usize| falls.iter().any(|(r, c)| r.contains(k) && alike(c));
    let all: Vec<usize> = (0..motion.spots.len()).filter(moving).collect();
    let falling = all.iter().copied().filter(in_fall).count();
    falling as f64 > MOST * all.len() as f64
}

/// Lengths in the wrong unit, or slow motion that was not declared.
pub fn wrong_size(project: &Project, motion: &Motion) -> Option<Note> {
    let fall = falling(project, motion)?;
    let a = fall.acceleration.length();
    if fall.sigma > CLOSE * a {
        return None;
    }
    let width = motion.width * motion.metres?;
    slow_motion(project, a, width).or_else(|| wrong_unit(a, width))
}

fn slow_motion(project: &Project, a: f64, width: f64) -> Option<Note> {
    let rate = project.clip.rate;
    if project.filmed_at.is_some() || rate <= 0.0 || width < *LIKELY.start() {
        return None;
    }
    let slower = |filmed: f64| filmed / rate;
    let fits = SPEEDS.into_iter().any(|filmed| {
        let k = slower(filmed);
        // Odd ratios near 2 would take in the Moon.
        let usual = k > 3.9 || (k - 2.0).abs() < 0.05;
        usual && (a * k * k / G - 1.0).abs() < CLOSE
    });
    // The speed is not given, as it was chosen for the size that it leads to.
    fits.then(|| Note {
        text: "Was this filmed in slow motion? Check the camera's setting.".into(),
        frame: None,
        fix: Fix::CheckFilmedAt,
    })
}

fn wrong_unit(a: f64, width: f64) -> Option<Note> {
    /// Between mm, cm and m, either way.
    const MIXED: [f64; 6] = [10.0, 100.0, 1000.0, 0.1, 0.01, 0.001];
    let mixed = MIXED.into_iter().any(|by| {
        let close = (a * by / G - 1.0).abs() < ROUGH;
        close && LIKELY.contains(&(width * by))
    });
    // Nor are the units given, for the same reason.
    mixed.then(|| Note {
        text: "Check the length that you typed for the scale. Is its unit right?".into(),
        frame: None,
        fix: Fix::CheckScale,
    })
}

/// A camera that was not level when it filmed something falling.
///
/// The angle is not given. It comes from the points, so whoever took it over would
/// find no sideways acceleration, whether there was one or not.
pub fn tilted(project: &Project, motion: &Motion) -> Option<Note> {
    let fall = falling(project, motion)?;
    let (a, v) = (fall.acceleration, fall.velocity);
    if (a.length() / G - 1.0).abs() > ROUGH {
        return None;
    }
    let turn = a.x.atan2(-a.y);
    // Air slows a throw sideways too, always against the way it goes.
    let against = a.x * v.x < 0.0;
    let air = if against {
        v.length() * v.x.abs() / (LIGHT * LIGHT)
    } else {
        0.0
    };
    let sure = turn.abs() > LEVEL + air + 2.0 * fall.sigma / G;
    (sure && turn.abs() < DOWN).then(|| Note {
        text: "The camera may have been tilted. Line up the y axis with something upright in the \
               picture, such as a door frame."
            .into(),
        frame: None,
        fix: Fix::CheckAxes,
    })
}
