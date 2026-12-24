//! Momentum and kinetic energy frame by frame.

use super::steady::{Model, check_all};
use super::{Body, BodyError, Moving, SAME_FRAME};
use crate::kinematics::{State, Vector, differentiate};
use serde::{Deserialize, Serialize};

/// What every object was doing in one frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    pub time: f64,
    pub objects: Vec<Moving>,
    pub total: Moving,
}

/// Momentum and energy in each frame that shows every object. `window` is as for
/// [`differentiate`], and `scale_uncertainty` as for [`super::steady`].
///
/// Uncertainties are of each value by itself. Those of the masses and scale move
/// every frame in step, so they do not explain a change from one frame to the
/// next. Errors in tracking different objects are taken to be unrelated. Close to
/// a collision the window takes in the motion on both sides and blurs it. Use
/// [`super::collide`] there.
pub fn moments(
    bodies: &[Body],
    window: usize,
    scale_uncertainty: f64,
) -> Result<Vec<Moment>, BodyError> {
    check_all(bodies, scale_uncertainty)?;
    let moment = |(time, velocities): (f64, Vec<Vector>)| {
        let model = Model::at_moment(bodies, &velocities, scale_uncertainty);
        Moment {
            time,
            objects: model.each(0),
            total: model.total(0),
        }
    };
    let frames = in_every_frame(bodies, window, |s| s.velocity)?;
    Ok(frames.into_iter().map(moment).collect())
}

/// One vector of each object, in each frame that has them all.
pub fn in_every_frame(
    bodies: &[Body],
    window: usize,
    pick: impl Fn(&State) -> Option<Vector>,
) -> Result<Vec<(f64, Vec<Vector>)>, BodyError> {
    let states: Vec<Vec<State>> = bodies
        .iter()
        .map(|b| differentiate(&b.track, window))
        .collect();
    let (first, others) = states.split_first().ok_or(BodyError::NoObjects)?;
    let frame = |state: &State| {
        let mut row = vec![pick(state)?];
        for other in others {
            row.push(pick(at_time(other, state.time)?)?);
        }
        Some((state.time, row))
    };
    let found: Vec<(f64, Vec<Vector>)> = first.iter().filter_map(frame).collect();
    if found.is_empty() {
        let short = |s: &Vec<State>| s.iter().all(|s| pick(s).is_none());
        let name = states
            .iter()
            .position(short)
            .map(|k| bodies[k].name.clone());
        return Err(name.map_or(BodyError::NeverTogether, BodyError::TooFewPoints));
    }
    Ok(found)
}

fn at_time(states: &[State], time: f64) -> Option<&State> {
    let k = states.partition_point(|s| s.time < time - SAME_FRAME);
    states.get(k).filter(|s| s.time <= time + SAME_FRAME)
}
