//! The physics of one or more tracked objects.
//!
//! Tracks must come from one video and count time from the same moment, so that
//! a frame has the same time in each.

mod carry;
mod centre;
mod collision;
mod contact;
mod lines;
mod moments;
mod path;
mod steady;
mod turning;
mod vectors;

pub use centre::{Motion, Reference, centre_of_mass, relative};
pub use collision::{Collision, Comparison, Restitution, Verdict, collide};
pub use contact::{Contact, find_contact};
pub use moments::{Moment, moments};
pub use path::{PathLength, path_length, path_length_followed};
pub use steady::{Moving, Span, Steady, steady};
pub use turning::{Turn, Turning, turning, turning_followed};
pub use vectors::{Quantity, Resultant, Vectors, vectors};

use crate::geom::Measured;
use crate::kinematics::Sample;
use lines::MIN_FRAMES;
use thiserror::Error;

/// Two times closer than this, in seconds, are the same frame.
const SAME_FRAME: f64 = 1e-6;

/// A tracked object.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub name: String,
    pub mass: Measured,
    /// How much nearer the camera it is than the scale, as a fraction of the
    /// distance from the camera to the scale. Lengths read too large by about
    /// this fraction. Negative if it is further away.
    ///
    /// Objects given the same figure are taken to move in one plane and to share
    /// its error, which then stretches everything alike as the scale's does.
    pub nearer: Measured,
    /// Positions in time order. Leave out frames where it was not seen.
    pub track: Vec<Sample>,
}

impl Body {
    /// An object as far from the camera as the scale.
    pub fn new(name: impl Into<String>, mass: Measured, track: Vec<Sample>) -> Self {
        Self {
            name: name.into(),
            mass,
            nearer: Measured::default(),
            track,
        }
    }

    fn check(&self) -> Result<(), BodyError> {
        let name = || self.name.clone();
        let good = |m: Measured| m.value.is_finite() && m.sigma.is_finite() && m.sigma >= 0.0;
        if !good(self.mass) || self.mass.value <= 0.0 {
            return Err(BodyError::BadMass(name()));
        }
        if !good(self.nearer) || self.nearer.value >= 1.0 {
            return Err(BodyError::BadDistance(name()));
        }
        if self.track.windows(2).any(|w| w[1].time <= w[0].time) {
            return Err(BodyError::OutOfOrder(name()));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum BodyError {
    #[error("The mass of {0} must be a positive number, with an uncertainty of zero or more.")]
    BadMass(String),
    #[error("{0} cannot be nearer the camera than the camera itself.")]
    BadDistance(String),
    #[error("The points of {0} are not in time order.")]
    OutOfOrder(String),
    #[error("The scale's uncertainty must be a number, zero or more.")]
    BadScale,
    #[error(
        "A collision can only be worked out in metres, and the unit of these positions is \"{0}\". Set the scale in metres, for example 0.30 m for 30 cm."
    )]
    NotMetres(String),
    #[error("The frames before the contact must end before the frames after it begin.")]
    SpansOverlap,
    #[error("No clear collision was found. Mark the frames before and after the contact yourself.")]
    NoContact,
    #[error("These objects are never seen in the same frame.")]
    NeverTogether,
    #[error(
        "These objects are at different distances from the camera, so their positions cannot be combined."
    )]
    DifferentDistances,
    #[error("{0} needs a position in at least three frames.")]
    TooFewPoints(String),
    #[error("{0} is never far enough from the centre to tell which way it lies.")]
    AtCentre(String),
    #[error("The direction must be an angle, with an uncertainty of zero or more.")]
    BadDirection,
    #[error("Choose at least one object.")]
    NoObjects,
    #[error(
        "Every object must be seen in the same {MIN_FRAMES} frames or more {span}. There are {found}."
    )]
    TooFewFrames { span: String, found: usize },
}

/// The frames in which every track has a point, one row each.
fn shared_frames(tracks: &[&[Sample]]) -> Vec<Vec<Sample>> {
    let Some((first, others)) = tracks.split_first() else {
        return Vec::new();
    };
    let mut next = vec![0; others.len()];
    let mut rows = Vec::new();
    for sample in first.iter().filter(|s| is_usable(s)) {
        let mut row = vec![*sample];
        for (track, k) in others.iter().zip(&mut next) {
            while *k < track.len() && track[*k].time < sample.time - SAME_FRAME {
                *k += 1;
            }
            let found = track.get(*k).filter(|s| is_usable(s));
            row.extend(found.filter(|s| s.time <= sample.time + SAME_FRAME));
        }
        if row.len() == tracks.len() {
            rows.push(row);
        }
    }
    rows
}

fn is_usable(s: &Sample) -> bool {
    let c = s.cov;
    s.time.is_finite() && s.position.is_finite() && (c.xx + c.xy + c.yy).is_finite()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{Cov2, Point};

    fn track(frames: &[u32]) -> Vec<Sample> {
        let at = |i: &u32| Sample {
            time: f64::from(*i) / 30.0,
            position: Point::new(f64::from(*i), 0.0),
            cov: Cov2::round(0.1),
        };
        frames.iter().map(at).collect()
    }

    #[test]
    fn only_frames_with_every_object_are_shared() {
        let (a, mut b) = (track(&[0, 1, 2, 4, 5, 7]), track(&[1, 2, 3, 4, 7, 8]));
        b[1].position.x = f64::NAN;
        let rows = shared_frames(&[&a, &b]);
        let frames: Vec<f64> = rows.iter().map(|r| r[1].position.x).collect();
        assert_eq!(frames, [1.0, 4.0, 7.0]);
        assert!(rows.iter().all(|r| r[0].position == r[1].position));
        assert!(shared_frames(&[&a, &[]]).is_empty());
    }

    #[test]
    fn impossible_objects_are_refused() {
        let body = |mass, sigma| Body::new("Trolley A", Measured::new(mass, sigma), track(&[0, 1]));
        assert_eq!(body(0.5, 0.01).check(), Ok(()));
        for (mass, sigma) in [(0.0, 0.0), (-1.0, 0.0), (f64::NAN, 0.0), (1.0, -0.1)] {
            let refused = body(mass, sigma).check();
            assert_eq!(refused, Err(BodyError::BadMass("Trolley A".into())));
        }
        let mut late = body(0.5, 0.0);
        late.track.reverse();
        assert_eq!(late.check(), Err(BodyError::OutOfOrder("Trolley A".into())));
        let mut close = body(0.5, 0.0);
        close.nearer.value = 1.0;
        assert_eq!(
            close.check(),
            Err(BodyError::BadDistance("Trolley A".into()))
        );
    }
}
