//! How uncertain a scale leaves a motion if its error differs over the picture.

use super::shared::Shift;
use super::{Analysis, Row, bounces, runs};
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
        Self::with(project, object, placed)
    }

    /// The same for any scale, even if one fraction would do for it.
    pub fn with(
        project: &Project,
        object: &TrackedObject,
        placed: &'static str,
    ) -> Result<Self, CalibrationError> {
        let ruler = Ruler::new(project)?;
        let (pairs, share) = ruler.doubts();
        let analysis = |mapping: Mapping| Self::motion(project, object, &mapping);
        let pairs = pairs.iter().map(|pair| pair.map(analysis)).collect();
        Ok(Self {
            pairs,
            share,
            placed,
        })
    }

    /// Only where the object was and how it moved, as nothing more is needed of a pair.
    pub fn motion(project: &Project, object: &TrackedObject, mapping: &Mapping) -> Analysis {
        let points = runs::used(project, object, mapping).points;
        let motions = runs::motions(project, object, &points);
        Analysis {
            rows: runs::rows(object, &points, &motions, mapping),
            bounces: bounces::found(object, &points, &motions, mapping),
            ..Analysis::default()
        }
    }

    /// How many standard errors out the things in the pairs are.
    pub fn step(&self) -> f64 {
        0.5 / self.share
    }

    /// Something else is uncertain: what the motion would be with it out by
    /// [`Marked::step`] one way and the other.
    pub fn add(&mut self, pair: [Analysis; 2]) {
        self.pairs.push(pair);
    }

    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty()
    }

    /// How many things are uncertain.
    pub fn pairs(&self) -> usize {
        self.pairs.len()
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

    /// How far one standard error of each thing moves every row. Nothing if a place is lost
    /// when the marks move, as it could then be anywhere.
    pub fn shifts(&self, rows: &[Row]) -> Option<Vec<Vec<Shift>>> {
        let shifts = |[a, b]: &[Analysis; 2]| {
            let is_whole = |moved: &Analysis| {
                let frames = moved.rows.iter().map(|row| row.frame);
                frames.eq(rows.iter().map(|row| row.frame))
            };
            let pairs = a.rows.iter().zip(&b.rows);
            let by = |(a, b): (&Row, &Row)| Shift::of(a).less(Shift::of(b)).times(self.share);
            (is_whole(a) && is_whole(b)).then(|| pairs.map(by).collect())
        };
        self.pairs.iter().map(shifts).collect()
    }

    /// The standard error of such a value.
    pub fn error(&self, moved: &[[f64; 2]]) -> f64 {
        self.errors(moved).map(|e| e * e).sum::<f64>().sqrt()
    }
}
