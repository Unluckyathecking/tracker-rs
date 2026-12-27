//! Undoing what a tilted camera and a bulging lens do to the picture.

use super::{Session, Step};
use crate::model::Unit;
use tracker_core::calibration::{Calibration, Mapping, Replaced, Scale};
use tracker_core::geom::Point;
use tracker_core::measure::Ruler;
use tracker_core::project::Project;

/// Undo has to tell this one apart.
pub(super) const SET_RECTANGLE: &str = "rectangle";

const WAIT: &str = "Wait until tracking has finished, or stop it first.";
const ZERO_UNSEEN: &str = "The zero point of the axes is not on the flat surface that this \
     rectangle shows, so nothing could be measured from it. Check the corners, or move the \
     zero point first.";
const SAYS_LITTLE: &str = "This edge says too little about the lens. Choose a long one near a \
     side of the picture, not through its middle, and click along all of it.";

/// How many standard errors make a 95 % interval.
const WIDE: f64 = 1.96;

/// What a correction would do to the measurements, before it is used.
#[derive(Clone, Debug)]
pub struct Corrected {
    pub calibration: Calibration,
    /// What it takes the place of.
    pub note: Option<&'static str>,
    /// For a grid of squares over the picture: from the bottom left corner of the
    /// rectangle, along its bottom side. Without a rectangle, from the middle of the
    /// picture.
    pub mapping: Mapping,
    /// How large the squares are.
    pub square: f64,
    /// How far out lengths could be, as 95 % intervals. For a rectangle, in its middle and
    /// at its worst corner. For an edge, from the bend alone, in the middle of the picture
    /// and at its worst corner.
    pub errors: [f64; 2],
    /// The edge is as straight as clicks can show, so there is nothing to correct.
    pub is_straight: bool,
}

impl Session {
    /// What a rectangle of this real width and height would do. Everything is then measured
    /// in its unit.
    pub fn straightened(
        &self,
        corners: [Point; 4],
        size: (f64, f64),
        unit: Unit,
    ) -> Result<Corrected, String> {
        let now = &self.project().calibration;
        let found = now.with_rectangle(corners, size);
        let mut found = found.map_err(|why| why.to_string())?;
        found.calibration.unit = unit.symbol().into();
        let ruler = self.ruler(&found.calibration)?;
        let (mapping, square) = self.squares(&found.calibration)?;
        let error = |at| WIDE * ruler.scale_error_at(at).unwrap_or(f64::INFINITY);
        let middle = mapping.to_pixel(Point::new(size.0, size.1) * 0.5);
        let worst = corners.map(error).into_iter().fold(0.0, f64::max);
        Ok(Corrected {
            errors: [error(middle), worst],
            is_straight: false,
            mapping,
            square,
            calibration: found.calibration,
            note: found.note,
        })
    }

    /// Measure on the flat surface of this rectangle. Then the tool is done.
    pub fn set_rectangle(
        &mut self,
        corners: [Point; 4],
        size: (f64, f64),
        unit: Unit,
    ) -> Result<(), String> {
        let found = self.straightened(corners, size, unit)?;
        self.correct(SET_RECTANGLE, found.calibration)?;
        // A line that had no length yet would take its place again.
        self.draft = None;
        if self.step == Step::Length {
            self.leave_length();
        }
        Ok(())
    }

    /// Lengths are in pixels then, as it was the scale too.
    pub fn remove_rectangle(&mut self) -> Result<(), String> {
        let calibration = Calibration {
            scale: None,
            angle: 0.0,
            ..self.project().calibration.clone()
        };
        self.correct("removing the rectangle", calibration)
    }

    /// What points along an edge that is really straight would do.
    pub fn unbent(&self, edge: &[Point]) -> Result<Corrected, String> {
        let now = &self.project().calibration;
        let Replaced { calibration, note } = now.with_straight_edge(edge).ok_or(SAYS_LITTLE)?;
        let sigma = calibration.bulge_error().ok_or(SAYS_LITTLE)?;
        self.ruler(&calibration)?;
        let (mapping, square) = self.squares(&calibration)?;
        // Nothing but the bend, or a tilt would count here too.
        let flat = Calibration {
            scale: None,
            ..calibration.clone()
        };
        let flat = self.ruler(&flat)?;
        let error = |at| WIDE * flat.scale_error_at(at).unwrap_or(f64::INFINITY);
        let (w, h) = (self.clip.width as f64, self.clip.height as f64);
        let corners = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)];
        let worst = corners.map(|(x, y)| error(Point::new(x, y)));
        Ok(Corrected {
            errors: [
                error(calibration.lens.centre),
                worst.into_iter().fold(0.0, f64::max),
            ],
            is_straight: calibration.lens.bulge.abs() < WIDE * sigma,
            mapping,
            square,
            calibration,
            note,
        })
    }

    pub fn set_edge(&mut self, edge: &[Point]) -> Result<(), String> {
        let found = self.unbent(edge)?;
        self.correct("straight edge", found.calibration)
    }

    pub fn remove_edge(&mut self) -> Result<(), String> {
        let without = self.project().calibration.without_edge();
        self.correct("removing the straight edge", without)
    }

    fn correct(&mut self, label: &'static str, calibration: Calibration) -> Result<(), String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        self.edit(label, |project| project.calibration = calibration);
        self.put_away();
        Ok(())
    }

    /// For a calibration that is not in use yet, or why it cannot be.
    fn ruler(&self, calibration: &Calibration) -> Result<Ruler, String> {
        let project = self.project();
        let zero = project.zero().place;
        let ruler = Ruler::new(&self.bare(calibration, zero)).map_err(|why| why.to_string())?;
        let has_marks = project
            .objects
            .iter()
            .any(|object| !object.marks.is_empty());
        let has_zero = has_marks || calibration.origin.is_some();
        if has_zero && calibration.has_rectangle() && ruler.scale_error_at(zero).is_none() {
            return Err(ZERO_UNSEEN.into());
        }
        Ok(ruler)
    }

    /// See [`Corrected::mapping`] and [`Corrected::square`].
    fn squares(&self, calibration: &Calibration) -> Result<(Mapping, f64), String> {
        let level = Calibration {
            angle: 0.0,
            ..calibration.clone()
        };
        let (from, square, level) = match calibration.scale {
            Some(Scale::Rectangle {
                corners,
                width,
                height,
            }) => {
                // Not so small beside a long side that they would be all there is to see.
                let square = (width.min(height) / 2.0).max(width.max(height) / 12.0);
                (corners[0], square, level)
            }
            _ => {
                let flat = Calibration {
                    scale: None,
                    ..level
                };
                (calibration.lens.centre, self.clip.height as f64 / 8.0, flat)
            }
        };
        let mapping = self.bare(&level, from).mapping();
        Ok((mapping.map_err(|why| why.to_string())?, square))
    }

    /// The project with another calibration and no points, which are slow to copy.
    fn bare(&self, calibration: &Calibration, zero: Point) -> Project {
        Project {
            calibration: Calibration {
                origin: Some(zero),
                ..calibration.clone()
            },
            ..Project::new(self.project().clip.clone())
        }
    }
}
