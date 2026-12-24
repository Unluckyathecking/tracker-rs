//! A scale from several marks along one ruler.

use super::Session;
use super::camera::WIDE;
use super::change::SET_MARKS;
use crate::model::Unit;
use tracker_core::calibration::{Calibration, Mapping, Scale};
use tracker_core::geom::Point;

/// What marks along a ruler would do to the measurements.
#[derive(Clone, Debug)]
pub struct Graduated {
    pub calibration: Calibration,
    /// From the first mark, level with the picture.
    pub mapping: Mapping,
    /// What came of the marks, and what they take the place of.
    pub notes: Vec<String>,
    /// How far out lengths could be beside the ruler, as a 95 % interval: where that is
    /// least along it, and where it is most.
    pub errors: [f64; 2],
}

/// Marks clicked in any order, from one end of the ruler to the other. The first click
/// is in the half that comes first.
fn along_ruler(marks: &[Point]) -> Vec<Point> {
    let mut ends = (Point::default(), Point::default());
    for (k, a) in marks.iter().enumerate() {
        for b in &marks[k + 1..] {
            if a.distance(*b) > ends.0.distance(ends.1) {
                ends = (*a, *b);
            }
        }
    }
    let far = |p: &Point| p.distance(ends.0) > p.distance(ends.1);
    let (from, to) = if marks.first().is_some_and(far) {
        (ends.1, ends.0)
    } else {
        ends
    };
    let way = to - from;
    let place = |p: &Point| (*p - from).x * way.x + (*p - from).y * way.y;
    let mut sorted = marks.to_vec();
    sorted.sort_by(|a, b| place(a).total_cmp(&place(b)));
    sorted
}

/// Dividing a length into steps would make 0.7 m seven of 0.09999999999999999 m.
fn rounded(length: f64) -> f64 {
    format!("{length:.11e}").parse().unwrap_or(length)
}

impl Session {
    /// What these marks would do, each this far from the next on the real ruler.
    pub fn graduated(
        &self,
        marks: &[Point],
        spacing: f64,
        unit: Unit,
    ) -> Result<Graduated, String> {
        let marks = along_ruler(marks);
        let now = &self.project().calibration;
        let before = Calibration {
            // From the bottom of a rectangle, it means nothing beside a ruler.
            angle: if self.has_rectangle() { 0.0 } else { now.angle },
            unit: unit.symbol().into(),
            ..now.clone()
        };
        let found = before
            .with_marks(&marks, spacing)
            .map_err(|why| why.to_string())?;
        let calibration = found.calibration;
        let ruler = self.ruler(&calibration)?;
        let error = |at: &Point| ruler.scale_error_at(*at).unwrap_or(f64::INFINITY);
        let errors = marks.iter().map(error);
        let least = errors.clone().fold(f64::INFINITY, f64::min);
        let most = errors.fold(0.0, f64::max);
        let notes = [calibration.about_marks(), found.note.map(String::from)];
        Ok(Graduated {
            mapping: self.level(&calibration, marks[0])?,
            notes: notes.into_iter().flatten().collect(),
            errors: [WIDE * least, WIDE * most],
            calibration,
        })
    }

    /// Take the scale from these marks. Then the tool is done.
    pub fn set_marks(&mut self, marks: &[Point], spacing: f64, unit: Unit) -> Result<(), String> {
        let found = self.graduated(marks, spacing, unit)?;
        self.correct(SET_MARKS, found.calibration)
    }

    /// All the marks along the ruler in use with the length of one step, if there are
    /// any between its two ends.
    pub fn ruler_marks(&self) -> Option<(Vec<Point>, f64)> {
        let calibration = &self.project().calibration;
        let between = &calibration.marks_between;
        let Some(Scale::Line { a, b, length }) = calibration.scale else {
            return None;
        };
        if between.is_empty() {
            return None;
        }
        let marks = [&[a][..], between, &[b]].concat();
        let step = length / (marks.len() - 1) as f64;
        Some((marks, rounded(step)))
    }

    /// Only the two ends are used then.
    pub fn remove_marks(&mut self) -> Result<(), String> {
        let calibration = Calibration {
            marks_between: Vec::new(),
            ..self.project().calibration.clone()
        };
        self.correct("removing the marks between the ends", calibration)
    }
}
