//! The centre of mass, and motion as seen from it or from another object.

use super::{Body, BodyError, SAME_FRAME, is_usable, shared_frames};
use crate::geom::{Cov2, Measured, Point};
use crate::kinematics::{Sample, State, Vector, differentiate};
use serde::{Deserialize, Serialize};

/// Where motion is measured from.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Reference {
    /// A place that does not move.
    Place(Point),
    /// Another object, by its number in the list.
    Object(usize),
    /// The centre of mass of every object in the list.
    CentreOfMass,
}

/// Motion that depends on more than one track.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Motion {
    /// Only for frames in which every object needed has a position.
    pub states: Vec<State>,
    /// What to know before trusting the numbers.
    pub notes: Vec<String>,
}

/// Motion of the centre of mass. `window` is as for [`differentiate`].
///
/// Uncertainties include those of the masses. As for a single track, they leave
/// out those of the scale and of the distance from the camera, which stretch
/// everything alike.
pub fn centre_of_mass(bodies: &[Body], window: usize) -> Result<Motion, BodyError> {
    motion(bodies, None, Reference::Place(Point::default()), window)
}

/// Motion of one object as seen from somewhere else, without turning the axes.
/// Uncertainties are as for [`centre_of_mass`].
pub fn relative(
    bodies: &[Body],
    object: usize,
    to: Reference,
    window: usize,
) -> Result<Motion, BodyError> {
    motion(bodies, Some(object), to, window)
}

fn motion(
    bodies: &[Body],
    object: Option<usize>,
    to: Reference,
    window: usize,
) -> Result<Motion, BodyError> {
    let masses: Vec<f64> = bodies.iter().map(|b| b.mass.value).collect();
    let mixed = mix(bodies, object, to, &masses)?;
    let mut states = differentiate(&mixed.track, window);
    // A wrong mass moves every frame in step, so it must not pass for noise. See
    // what each mass does by itself.
    for changed in with_each_mass_off(bodies) {
        let other = differentiate(&mix(bodies, object, to, &changed)?.track, window);
        states = states
            .iter()
            .zip(&other)
            .map(|(a, b)| widen(a, b))
            .collect();
    }
    Ok(Motion {
        states,
        notes: mixed.notes,
    })
}

/// The masses, with one of them off by its uncertainty, for each that has one.
pub fn with_each_mass_off(bodies: &[Body]) -> Vec<Vec<f64>> {
    let off = |k: usize| {
        let mass = |(j, b): (usize, &Body)| b.mass.value + if j == k { b.mass.sigma } else { 0.0 };
        bodies.iter().enumerate().map(mass).collect()
    };
    (0..bodies.len())
        .filter(|k| bodies[*k].mass.sigma > 0.0)
        .map(off)
        .collect()
}

/// Count the difference between two results as a further uncertainty.
pub fn also(m: Measured, other: Measured) -> Measured {
    Measured::new(m.value, m.sigma.hypot(other.value - m.value))
}

fn widen(state: &State, other: &State) -> State {
    let both = |a: Vector, b: Vector| Vector {
        x: also(a.x, b.x),
        y: also(a.y, b.y),
    };
    State {
        time: state.time,
        position: both(state.position, other.position),
        velocity: state.velocity.zip(other.velocity).map(|(a, b)| both(a, b)),
        acceleration: (state.acceleration.zip(other.acceleration)).map(|(a, b)| both(a, b)),
    }
}

/// A track made by adding up others.
pub struct Mixed {
    pub track: Vec<Sample>,
    pub notes: Vec<String>,
}

/// One object, or the centre of mass if `object` is `None`, as seen from `to`.
///
/// One list of weights does both, so an object that is itself part of the centre
/// of mass is not counted as two independent measurements.
pub fn mix(
    bodies: &[Body],
    object: Option<usize>,
    to: Reference,
    masses: &[f64],
) -> Result<Mixed, BodyError> {
    let total: f64 = masses.iter().sum();
    let weights = |of: Option<usize>| -> Vec<f64> {
        let one = |k| of.map_or(masses[k] / total, |of| f64::from(u8::from(k == of)));
        (0..bodies.len()).map(one).collect()
    };
    let (origin, away) = match to {
        Reference::Place(p) => (p, vec![0.0; bodies.len()]),
        Reference::Object(k) => (Point::default(), weights(Some(k))),
        Reference::CentreOfMass => (Point::default(), weights(None)),
    };
    let named = [
        object,
        if let Reference::Object(k) = to {
            Some(k)
        } else {
            None
        },
    ];
    if bodies.is_empty() || named.iter().flatten().any(|k| *k >= bodies.len()) {
        return Err(BodyError::NoObjects);
    }
    let weights: Vec<f64> = (weights(object).iter().zip(&away))
        .map(|(a, b)| a - b)
        .collect();
    let used: Vec<(&Body, f64)> = (bodies.iter().zip(weights))
        .enumerate()
        .filter(|(k, _)| {
            // The centre of mass needs everyone, whatever the weights come to.
            object.is_none() || to == Reference::CentreOfMass || named.contains(&Some(*k))
        })
        .map(|(_, pair)| pair)
        .collect();
    for (body, _) in &used {
        body.check()?;
    }
    add_up(&used, origin)
}

fn add_up(used: &[(&Body, f64)], origin: Point) -> Result<Mixed, BodyError> {
    // Objects at different distances are seen along different lines from the same
    // place in the picture, so their positions have no common origin.
    let nearer = used[0].0.nearer.value;
    if used.iter().any(|(b, _)| b.nearer.value != nearer) {
        return Err(BodyError::DifferentDistances);
    }
    let size = 1.0 - nearer;
    let tracks: Vec<&[Sample]> = used.iter().map(|(b, _)| b.track.as_slice()).collect();
    let rows = shared_frames(&tracks);
    if rows.is_empty() {
        return Err(BodyError::NeverTogether);
    }
    let add = |row: &Vec<Sample>| {
        let (mut position, mut cov) = (Point::default() - origin, Cov2::default());
        for (s, (_, weight)) in row.iter().zip(used) {
            position = position + s.position * *weight;
            cov = cov + s.cov.through([[*weight, 0.0], [0.0, *weight]]);
        }
        Sample {
            time: row[0].time,
            position: position * size,
            cov: cov.through([[size, 0.0], [0.0, size]]),
        }
    };
    let missing = frames_seen(&tracks) - rows.len();
    let s = if missing == 1 { " has" } else { "s have" };
    let note =
        format!("{missing} frame{s} no value, because not every object has a position there.");
    Ok(Mixed {
        track: rows.iter().map(add).collect(),
        notes: (missing > 0).then_some(note).into_iter().collect(),
    })
}

/// The number of frames in which at least one of the objects has a position.
fn frames_seen(tracks: &[&[Sample]]) -> usize {
    let usable = tracks.iter().copied().flatten().filter(|s| is_usable(s));
    let mut times: Vec<f64> = usable.map(|s| s.time).collect();
    times.sort_by(f64::total_cmp);
    times.dedup_by(|a, b| *a - *b <= SAME_FRAME);
    times.len()
}
