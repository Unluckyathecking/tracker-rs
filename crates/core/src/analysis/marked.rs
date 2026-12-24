//! How uncertain a scale leaves a motion if its error differs over the picture.

use super::{Analysis, runs};
use crate::calibration::{CalibrationError, Mapping, Scale};
use crate::measure::Ruler;
use crate::project::{Project, TrackedObject};

/// What the motion would be if the marks along a ruler, or the corners of a rectangle,
/// were a little out. That moves some places more than others, so no one fraction gives
/// the error of a speed or a curve. Empty for a scale from two ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Marked {
    /// The analysis with each thing that is uncertain out one way and the other.
    pairs: Vec<[Analysis; 2]>,
    /// How much of the change between them makes a standard error.
    share: f64,
    /// What was placed, for the user.
    pub placed: &'static str,
}

impl Marked {
    pub fn new(project: &Project, object: &TrackedObject) -> Result<Self, CalibrationError> {
        let calibration = &project.calibration;
        let placed = if calibration.correction()?.is_some() {
            "marks on the ruler"
        } else if matches!(calibration.scale, Some(Scale::Rectangle { .. })) {
            "corners of the rectangle"
        } else {
            return Ok(Self::default());
        };
        let ruler = Ruler::new(project)?;
        let (pairs, share) = ruler.doubts();
        let analysis = |mapping: Mapping| Analysis {
            rows: runs::rows(
                project,
                object,
                &runs::used(project, object, &mapping).points,
                &mapping,
            ),
            ..Analysis::default()
        };
        let pairs = pairs.iter().map(|pair| pair.map(analysis)).collect();
        Ok(Self {
            pairs,
            share,
            placed,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// Something worked out for each pair, or none if any of them lacks it.
    pub fn each<T>(&self, of: impl Fn(&Analysis) -> Option<T>) -> Option<Vec<[T; 2]>> {
        let pairs = self.pairs.iter();
        pairs.map(|[a, b]| Some([of(a)?, of(b)?])).collect()
    }

    /// The standard error of a value that would be this for each pair.
    pub fn error(&self, moved: &[[f64; 2]]) -> f64 {
        let square = |[a, b]: &[f64; 2]| ((a - b) * self.share).powi(2);
        moved.iter().map(square).sum::<f64>().sqrt()
    }
}
