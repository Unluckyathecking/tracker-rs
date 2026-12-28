//! Turning about a point: angle, angular velocity and angular momentum.

use super::centre::{also, mix, with_each_mass_off};
use super::steady::check_all;
use super::{Body, BodyError, Reference};
use crate::geom::{Measured, Point};
use crate::kinematics::{Sample, State, differentiate, differentiate_followed, place_widening};
use crate::notation::seconds;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// One frame. Angles are in radians, anticlockwise from the x axis, and carry on
/// past a full turn without a jump.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    pub time: f64,
    pub radius: Measured,
    pub angle: Measured,
    pub angular_velocity: Option<Measured>,
    pub angular_acceleration: Option<Measured>,
    /// About the centre and as seen from it, as if the object were a point.
    pub angular_momentum: Option<Measured>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turning {
    pub turns: Vec<Turn>,
    /// Whether the angle between any two frames is sure to have the right number of whole
    /// turns in it. If not, a note says why.
    pub is_counted: bool,
    /// What to know before trusting the numbers.
    pub notes: Vec<String>,
}

/// How one object turns about a centre, which may itself move. `window` is as
/// for [`differentiate`], and `scale_uncertainty` as for [`super::steady`].
///
/// Uncertainties include those of the masses, and for the angular momentum those
/// of the scale and distance. They do not include the placing of a fixed centre:
/// off by a distance `e`, it shifts angles by up to `e / radius` and makes a
/// steady turn look uneven once a turn.
pub fn turning(
    bodies: &[Body],
    object: usize,
    about: Reference,
    window: usize,
    scale_uncertainty: f64,
) -> Result<Turning, BodyError> {
    let errors = Errors::Separate;
    turning_with(bodies, object, about, window, scale_uncertainty, errors)
}

/// As [`turning`], for objects that were followed from picture to picture. Neighbouring
/// places are then off together, which their scatter does not show, so every uncertainty is
/// wider. It still leaves out the error of the click that an object was followed from.
pub fn turning_followed(
    bodies: &[Body],
    object: usize,
    about: Reference,
    window: usize,
    scale_uncertainty: f64,
) -> Result<Turning, BodyError> {
    let errors = Errors::Followed;
    turning_with(bodies, object, about, window, scale_uncertainty, errors)
}

/// Whether the errors of neighbouring places go together more than they show.
#[derive(Clone, Copy, PartialEq)]
enum Errors {
    Separate,
    Followed,
}

impl Errors {
    /// How much further off a place may be than its scatter shows.
    fn widening(self) -> f64 {
        match self {
            Self::Separate => 1.0,
            Self::Followed => place_widening(),
        }
    }

    fn differentiate(self, part: &[Sample], window: usize) -> Vec<State> {
        match self {
            Self::Separate => differentiate(part, window),
            Self::Followed => differentiate_followed(&[part], window).concat(),
        }
    }
}

fn turning_with(
    bodies: &[Body],
    object: usize,
    about: Reference,
    window: usize,
    scale_uncertainty: f64,
    errors: Errors,
) -> Result<Turning, BodyError> {
    check_all(bodies, scale_uncertainty)?;
    let masses: Vec<f64> = bodies.iter().map(|b| b.mass.value).collect();
    let mixed = mix(bodies, Some(object), about, &masses)?;
    let mut notes = mixed.notes;
    let (mut turns, is_counted) = turns(&mixed.track, masses[object], window, errors, &mut notes);
    if turns.is_empty() {
        return Err(BodyError::AtCentre(bodies[object].name.clone()));
    }
    for changed in with_each_mass_off(bodies) {
        let other = mix(bodies, Some(object), about, &changed)?.track;
        let (other, _) = self::turns(&other, changed[object], window, errors, &mut Vec::new());
        for turn in &mut turns {
            let k = other.partition_point(|o| o.time < turn.time);
            if let Some(o) = other.get(k).filter(|o| o.time == turn.time) {
                *turn = widen(turn, o);
            }
        }
    }
    let nearer = bodies[object].nearer;
    let stretch = scale_uncertainty.hypot(nearer.sigma / (1.0 - nearer.value));
    let stretched = |m: Measured| Measured::new(m.value, m.sigma.hypot(2.0 * m.value * stretch));
    for turn in &mut turns {
        turn.angular_momentum = turn.angular_momentum.map(stretched);
    }
    Ok(Turning {
        turns,
        is_counted,
        notes,
    })
}

fn widen(turn: &Turn, other: &Turn) -> Turn {
    let both = |a: Option<Measured>, b: Option<Measured>| a.zip(b).map(|(a, b)| also(a, b));
    // The other count may have started a turn away.
    let shift = within_half_turn(other.angle.value - turn.angle.value);
    let angle = Measured::new(turn.angle.value + shift, 0.0);
    Turn {
        time: turn.time,
        radius: also(turn.radius, other.radius),
        angle: also(turn.angle, angle),
        angular_velocity: both(turn.angular_velocity, other.angular_velocity),
        angular_acceleration: both(turn.angular_acceleration, other.angular_acceleration),
        angular_momentum: both(turn.angular_momentum, other.angular_momentum),
    }
}

/// Each frame that has an angle, and whether whole turns were surely counted right.
fn turns(
    track: &[Sample],
    mass: f64,
    window: usize,
    errors: Errors,
    notes: &mut Vec<String>,
) -> (Vec<Turn>, bool) {
    let more = errors.widening();
    let polar = |s: &Sample| polar(s, more);
    let polar: Vec<Sample> = track.iter().filter_map(polar).collect();
    let unclear = track.len() - polar.len();
    if unclear > 0 {
        let s = if unclear == 1 { " has" } else { "s have" };
        notes.push(format!(
            "{unclear} frame{s} no angle, because the object is too close to the centre to tell its direction."
        ));
    }
    let wider = |m: Measured| Measured::new(m.value, m.sigma * more);
    let turn = |s: State| {
        let radius = wider(s.position.y);
        Turn {
            time: s.time,
            angle: wider(s.position.x),
            radius,
            angular_velocity: s.velocity.map(|v| v.x),
            angular_acceleration: s.acceleration.map(|a| a.x),
            angular_momentum: s.velocity.map(|v| momentum(mass, radius, v.x)),
        }
    };
    // Speeds are worked out within each part, because a wrong count of turns
    // between two parts would spoil them.
    let (parts, is_counted) = unwind(&polar, notes);
    let states = parts
        .iter()
        .flat_map(|part| errors.differentiate(part, window));
    (states.map(turn).collect(), is_counted)
}

/// `m r^2 w`.
fn momentum(mass: f64, radius: Measured, rate: Measured) -> Measured {
    let r = radius.value;
    let from_radius = 2.0 * r * rate.value * radius.sigma;
    Measured::new(
        mass * r * r * rate.value,
        mass * from_radius.hypot(r * r * rate.sigma),
    )
}

/// Angle as `x` and radius as `y`, so that both are treated like positions.
/// `None` where noise, `more` times what is stated, could put the object on any side of
/// the centre.
fn polar(s: &Sample, more: f64) -> Option<Sample> {
    const CLEAR: f64 = 4.0;
    let r = s.position.length();
    if r <= CLEAR * more * s.cov.sigma_max() {
        return None;
    }
    let (x, y) = (s.position.x / r, s.position.y / r);
    Some(Sample {
        time: s.time,
        position: Point::new(y.atan2(x), r),
        cov: s.cov.through([[-y / r, x / r], [x, y]]),
    })
}

fn within_half_turn(angle: f64) -> f64 {
    angle - TAU * (angle / TAU).round()
}

/// Angle turned from the point before `k`, if that was less than half a turn.
fn step(polar: &[Sample], k: usize) -> f64 {
    within_half_turn(polar[k].position.x - polar[k - 1].position.x)
}

/// Take out the jumps of a whole turn. Splits the track where the number of
/// turns during a gap is a guess. Also says whether none of them is.
fn unwind(polar: &[Sample], notes: &mut Vec<String>) -> (Vec<Vec<Sample>>, bool) {
    /// Beyond this in one step, it may as well have turned the other way.
    const FAST: f64 = 0.8 * PI;
    let Some(first) = polar.first() else {
        return (Vec::new(), true);
    };
    let mut gaps: Vec<f64> = polar.windows(2).map(|w| w[1].time - w[0].time).collect();
    gaps.sort_by(f64::total_cmp);
    let usual = gaps.get(gaps.len() / 2).copied().unwrap_or(0.0);
    let runs: Vec<&[Sample]> = polar
        .chunk_by(|a, b| b.time - a.time <= 1.5 * usual)
        .collect();

    let mut angle = first.position.x;
    let mut parts = vec![Vec::new()];
    let mut fast = false;
    for (n, run) in runs.iter().enumerate() {
        if n > 0 {
            let (turned, sure) = turned_unseen(runs[n - 1], run);
            angle += turned;
            if !sure {
                parts.push(Vec::new());
                notes.push(format!(
                    "The object was missing just before {} and may have made more or fewer turns than counted. Angles from there on could be out by whole turns.",
                    seconds(run[0].time, 3)
                ));
            }
        }
        for (k, sample) in run.iter().enumerate() {
            if k > 0 {
                let turned = step(run, k);
                fast |= turned.abs() > FAST;
                angle += turned;
            }
            let position = Point::new(angle, sample.position.y);
            let part = parts.last_mut().expect("starts with one");
            part.push(Sample {
                position,
                ..*sample
            });
        }
    }
    if fast {
        notes.push(
            "The object turns almost half way round between frames, so which way it turns is not certain. A higher frame rate would settle it."
                .into(),
        );
    }
    let is_counted = parts.len() == 1 && !fast;
    (parts, is_counted)
}

/// Angle turned between two runs of points, and whether the number of whole
/// turns in it is sure. Taken to carry on at the mean of the rates either side.
fn turned_unseen(before: &[Sample], after: &[Sample]) -> (f64, bool) {
    /// Steps to take a rate from. More would lag behind a changing rate.
    const STEPS: usize = 5;
    // Rate, and its uncertainty from the two points it runs between.
    let rate = |run: &[Sample]| {
        let (a, b) = (run.first()?, run.last()?);
        let time = b.time - a.time;
        let turned: f64 = (1..run.len()).map(|k| step(run, k)).sum();
        let noise = a.cov.sigma_x().hypot(b.cov.sigma_x());
        (time > 0.0).then(|| Measured::new(turned / time, noise / time))
    };
    let (end, start) = (before[before.len() - 1], after[0]);
    let seen = within_half_turn(start.position.x - end.position.x);
    let near = &before[before.len().saturating_sub(STEPS + 1)..];
    let far = &after[..after.len().min(STEPS + 1)];
    let Some((a, b)) = rate(near).zip(rate(far)) else {
        return (seen, false);
    };
    let gap = start.time - end.time;
    let expected = (a.value + b.value) / 2.0 * gap;
    let miss = within_half_turn(seen - expected);
    // It may have changed its rate all at once, early or late in the gap.
    let change = (a.value - b.value).abs() / 2.0 * gap;
    let noise = 3.0 * a.sigma.hypot(b.sigma) / 2.0 * gap;
    (expected + miss, miss.abs() + change + noise < FRAC_PI_2)
}
