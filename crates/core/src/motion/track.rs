//! A model turned into a track that no longer changes.

use super::{Moment, MotionError, MotionModel, Path};
use crate::calibration::CalibrationError;
use crate::geom::{Cov2, Point};
use crate::kinematics::{Sample, Vector, differentiate, is_usable};
use crate::project::Project;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Places in the picture that came from a model.
///
/// Like the marks of a tracked object they stay where they are in the picture when the
/// scale or the axes change. It is not a tracked object, so it cannot take part in
/// anything that is worked out from measurements, such as the zero of the axes, a fit
/// or a collision.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelTrack {
    pub name: String,
    /// By frame.
    pub places: BTreeMap<usize, ModelPlace>,
    /// What it was made from, as it was then.
    pub model: MotionModel,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelPlace {
    /// Seconds from the first frame of the video, as the file tells it.
    pub time: f64,
    pub pixel: Point,
}

impl Path {
    /// Keep this path as a track. Frames where it is out of sight are left out.
    pub fn keep(&self, model: &MotionModel) -> Result<ModelTrack, MotionError> {
        let place = |m: &Moment| {
            let time = m.video_time;
            Some((
                m.frame,
                ModelPlace {
                    time,
                    pixel: m.pixel?,
                },
            ))
        };
        let places: BTreeMap<_, _> = self.moments.iter().filter_map(place).collect();
        if places.is_empty() {
            return Err(MotionError::OutOfSight);
        }
        Ok(ModelTrack {
            name: self.name.clone(),
            places,
            model: model.clone(),
        })
    }
}

impl ModelTrack {
    /// The name to show, which says what it is.
    pub fn label(&self) -> String {
        format!("{} (model)", self.name)
    }

    /// Its motion in real units, with speeds and accelerations found from the places as
    /// they are for a tracked object, so that the two can be compared.
    pub fn motion(&self, project: &Project) -> Result<Vec<Moment>, CalibrationError> {
        let mapping = project.mapping()?;
        let (zero, scale) = (project.zero().time, project.time_scale());
        let sample = |place: &ModelPlace| Sample {
            time: (place.time - zero) * scale,
            position: mapping.to_world(place.pixel),
            cov: Cov2::default(),
        };
        let pairs = self
            .places
            .iter()
            .map(|(k, place)| (k, place, sample(place)));
        let usable: Vec<_> = pairs.filter(|(.., sample)| is_usable(sample)).collect();
        let samples: Vec<Sample> = usable.iter().map(|(.., sample)| *sample).collect();
        let states = differentiate(&samples, project.window);
        let middle = |v: Vector| Point::new(v.x.value, v.y.value);
        let moments = usable
            .iter()
            .zip(states)
            .map(|((frame, place, sample), state)| Moment {
                frame: **frame,
                video_time: place.time,
                time: state.time,
                position: sample.position,
                velocity: state.velocity.map(middle),
                acceleration: state.acceleration.map(middle),
                pixel: Some(place.pixel),
            });
        Ok(moments.collect())
    }
}
