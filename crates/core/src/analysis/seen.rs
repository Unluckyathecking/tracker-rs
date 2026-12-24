//! The places of an object as they were measured, for whatever fits them in its own way.

use super::runs;
use crate::calibration::CalibrationError;
use crate::kinematics::Sample;
use crate::project::{Project, TrackedObject};

/// Where an object was seen in one frame, in real units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub frame: usize,
    /// The error is the place's own. It leaves out that of the scale, and that of the
    /// click it was followed from.
    pub sample: Sample,
    /// Places with the same number share the error of one click, so it moves them all
    /// alike. `None` for a place put by hand.
    pub run: Option<u32>,
}

impl Project {
    /// The places of an object that are used, in order of time. [`Project::analyse`] has
    /// the same ones, with speeds from a few neighbours of each.
    pub fn seen(&self, object: &TrackedObject) -> Result<Vec<Seen>, CalibrationError> {
        let used = runs::used(self, object, &self.mapping()?);
        let seen = used.points.into_iter().map(|point| Seen {
            frame: point.frame,
            sample: point.sample,
            run: point.run,
        });
        Ok(seen.collect())
    }
}
