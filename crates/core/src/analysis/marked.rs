//! How uncertain a scale leaves a motion if its error differs over the picture.

use super::{Analysis, runs};
use crate::calibration::{CalibrationError, Mapping, Scale};
use crate::measure::Ruler;
use crate::project::{Project, TrackedObject};

/// What the motion would be if the marks along a ruler, the corners of a rectangle or the
/// places along a straight edge were a little out. That moves some places more than others,
/// so no one fraction gives the error of a speed or a curve. Empty for a scale from two ends
/// alone.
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
        let is_bent = !calibration.edge.is_empty();
        let placed = match calibration.scale {
            _ if calibration.correction()?.is_some() => "marks on the ruler",
            Some(Scale::Rectangle { .. }) if is_bent => {
                "corners of the rectangle and the points on the straight edge"
            }
            Some(Scale::Rectangle { .. }) => "corners of the rectangle",
            Some(Scale::Line { .. }) if is_bent => "scale and the points on the straight edge",
            None if is_bent => "points on the straight edge",
            _ => return Ok(Self::default()),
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

    /// How far one standard error of each thing moves a value that would be this for each
    /// pair.
    pub fn errors(&self, moved: &[[f64; 2]]) -> impl Iterator<Item = f64> {
        moved.iter().map(|[a, b]| (a - b) * self.share)
    }

    /// The standard error of such a value.
    pub fn error(&self, moved: &[[f64; 2]]) -> f64 {
        self.errors(moved).map(|e| e * e).sum::<f64>().sqrt()
    }
}
