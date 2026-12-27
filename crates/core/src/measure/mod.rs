//! Measure lengths, angles and circles on a calibrated picture.
//!
//! Every reading carries two uncertainties: one from placing the tool, and one
//! from placing the scale, which shifts every reading of a clip together. Neither
//! covers a wrong real length for the scale, a bent lens left uncorrected, or
//! axes placed badly by hand. Axes set from [`known`] points are covered by the
//! ruler that comes with them. Marks along a ruler correct a bent lens, as far as they
//! settle it.

mod circle;
pub mod known;
mod lines;

pub use circle::Circle;
pub use lines::Tape;

use crate::calibration::{Calibration, CalibrationError, Correction, Mapping, Scale};
use crate::geom::{Cov2, Measured, Point};
use crate::project::Project;
use nalgebra::{SMatrix, SVector};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};
use thiserror::Error;

/// A place in the picture and how well it is known, in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub pixel: Point,
    pub cov: Cov2,
}

impl Place {
    /// A place put by hand. `error` is [`Calibration::click_error`].
    pub fn click(pixel: Point, error: f64) -> Self {
        Self {
            pixel,
            cov: Cov2::round(error),
        }
    }

    /// A place found by following an object. Its own uncertainty is only how far
    /// it may have strayed from the click that began the track, so the
    /// uncertainty of that click is added. `error` is [`Calibration::click_error`].
    pub fn tracked(pixel: Point, cov: Cov2, error: f64) -> Self {
        Self {
            pixel,
            cov: cov + Cov2::round(error),
        }
    }
}

/// One corner or end of a tool: fixed in the picture, or riding on a tracked
/// object whose place is known in some frames.
#[derive(Clone, Copy, Debug)]
pub enum End<'a> {
    Fixed(Place),
    Moving(&'a BTreeMap<usize, Place>),
}

impl End<'_> {
    fn in_frame(&self, frame: usize) -> Option<Place> {
        match self {
            Self::Fixed(place) => Some(*place),
            Self::Moving(places) => places.get(&frame).copied(),
        }
    }
}

/// Take a reading in each frame. `read` is given the ends in the order of `ends`.
/// A frame where any is missing gives [`MeasureError::NotSeen`], never a guess.
pub fn by_frame<T>(
    ends: &[End],
    frames: impl IntoIterator<Item = usize>,
    read: impl Fn(&[Place]) -> Result<T, MeasureError>,
) -> Vec<(usize, Result<T, MeasureError>)> {
    let in_frame = |frame| {
        let places: Option<Vec<Place>> = ends.iter().map(|end| end.in_frame(frame)).collect();
        read(&places.ok_or(MeasureError::NotSeen)?)
    };
    frames.into_iter().map(|f| (f, in_frame(f))).collect()
}

/// A value and the two parts of its uncertainty. Each is scaled so that 1.96 of
/// them make a 95 % interval.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub value: f64,
    /// From placing the ends of the tool. In a series taken frame by frame, the
    /// click on a fixed end, or the one that began a track, is shared by every
    /// frame, so averaging the series does not remove it.
    pub placing: f64,
    /// From placing the scale. Shared by every reading on the clip.
    pub scale: f64,
}

impl Reading {
    /// The value with its whole uncertainty.
    pub fn measured(self) -> Measured {
        Measured::new(self.value, self.placing.hypot(self.scale))
    }
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum MeasureError {
    #[error("The object was not found in this frame, so there is no reading.")]
    NotSeen,
    #[error("Part of the tool is outside the area that can be measured.")]
    OutOfReach,
    #[error("The ends are too close together to give a direction. Place them further apart.")]
    TooClose,
    #[error("A circle needs at least 3 points.")]
    TooFewPoints,
    #[error(
        "These points are too close to a straight line to give a circle. \
         Place them further round it."
    )]
    TooStraight,
    #[error(
        "These points are too close together, so a small slip could give quite another \
         circle. Place at least 3 well apart round it."
    )]
    TooCrowded,
    #[error(transparent)]
    Scale(#[from] CalibrationError),
}

/// Ends closer than this many standard uncertainties give no direction.
const CLEAR: f64 = 3.0;

/// How far a placing of the scale is moved to see its effect, in pixels.
const NUDGE: f64 = 0.01;

/// Takes measurements on a picture with one calibration.
///
/// Angles are in radians, anticlockwise as seen.
#[derive(Clone, Debug)]
pub struct Ruler {
    mapping: Mapping,
    /// The mapping with each number of the scale's placing nudged up and down.
    nudged: Vec<[Mapping; 2]>,
}

impl Ruler {
    /// Where zero is does not matter to a length, an angle or a radius.
    pub fn new(project: &Project) -> Result<Self, CalibrationError> {
        let (calibration, origin) = (&project.calibration, project.zero().place);
        if let Some(found) = calibration.correction()? {
            let moved = |doubts: &_| calibration.corrected(&found, doubts, origin);
            let error = calibration.click_error();
            return Self::set_by(
                moved(&Correction::SURE)?,
                Correction::CLICKS,
                |click, by| moved(&Correction::moved(click, by, error)),
            );
        }
        let clicks = match calibration.scale {
            None => 0,
            Some(Scale::Line { .. }) => 2,
            Some(Scale::Rectangle { .. }) => 4,
        };
        let mapping = calibration.mapping(origin)?;
        let mut ruler = Self::set_by(mapping, clicks, |click, by| {
            Calibration {
                scale: calibration.scale.map(|scale| shifted(scale, click, by)),
                ..calibration.clone()
            }
            .mapping(origin)
        })?;
        if let Some(error) = calibration.bulge_error() {
            // As far as all the clicks on the edge together would move it for this nudge.
            let by = error * NUDGE / calibration.click_error();
            let bent = |by| calibration.bulged(by).mapping(origin);
            ruler.nudged.push([bent(by)?, bent(-by)?]);
        }
        Ok(ruler)
    }

    /// How far out a short length here could be, as a fraction, from placing the scale and
    /// what corrects the camera: one standard error. `None` where nothing can be measured.
    pub fn scale_error_at(&self, pixel: Point) -> Option<f64> {
        const STEP: f64 = 4.0;
        let exact = |pixel| Place {
            pixel,
            cov: Cov2::default(),
        };
        let along = |by: Point| {
            let tape = self.tape(exact(pixel - by), exact(pixel + by)).ok()?;
            Some(tape.length.scale / tape.length.value)
        };
        let across = along(Point::new(STEP, 0.0))?;
        Some(across.max(along(Point::new(0.0, STEP))?))
    }

    /// A ruler whose mapping was set by a number of clicks. `moved` gives the
    /// mapping there would be with one of them moved.
    fn set_by<E>(
        mapping: Mapping,
        clicks: usize,
        moved: impl Fn(usize, Point) -> Result<Mapping, E>,
    ) -> Result<Self, E> {
        let mut nudged = Vec::new();
        for click in 0..clicks {
            for by in [Point::new(NUDGE, 0.0), Point::new(0.0, NUDGE)] {
                nudged.push([moved(click, by)?, moved(click, by * -1.0)?]);
            }
        }
        Ok(Self { mapping, nudged })
    }

    /// What each doubt about the scale would do: pairs of mappings with it out one way
    /// and the other, and how many of the change between them make a standard error.
    pub(crate) fn doubts(&self) -> (&[[Mapping; 2]], f64) {
        (&self.nudged, self.mapping.click_error() / (2.0 * NUDGE))
    }

    /// Covariance that placing the scale by hand gives to a set of values.
    /// `values` must not jump, so angles are best given as changes.
    fn scale_covariance<const N: usize>(
        &self,
        values: impl Fn(&Mapping) -> Result<[f64; N], MeasureError>,
    ) -> Result<SMatrix<f64, N, N>, MeasureError> {
        let mut cov = SMatrix::zeros();
        for [up, down] in self.doubts().0 {
            let change = SVector::from(values(up)?) - SVector::from(values(down)?);
            let effect = change * self.doubts().1;
            cov += effect * effect.transpose();
        }
        Ok(cov)
    }
}

fn shifted(scale: Scale, corner: usize, by: Point) -> Scale {
    match scale {
        Scale::Line { a, b, length } => {
            let (a, b) = if corner == 0 {
                (a + by, b)
            } else {
                (a, b + by)
            };
            Scale::Line { a, b, length }
        }
        Scale::Rectangle {
            mut corners,
            width,
            height,
        } => {
            corners[corner] = corners[corner] + by;
            Scale::Rectangle {
                corners,
                width,
                height,
            }
        }
    }
}

/// Whether a pixel shows a part of the plane in front of the camera.
///
/// Past the horizon of a tilted plane the mapping still gives numbers, but for
/// places behind the camera, and it turns the plane over there. Everywhere else
/// a step right and a step down in the picture make a clockwise turn in the
/// world too. A lens bent so far that it folds the picture shows in the same way.
pub fn is_in_view(mapping: &Mapping, pixel: Point) -> bool {
    const STEP: f64 = 0.01;
    let change = |by: Point| mapping.to_world(pixel + by) - mapping.to_world(pixel - by);
    let (right, down) = (change(Point::new(STEP, 0.0)), change(Point::new(0.0, STEP)));
    right.x * down.y - right.y * down.x < 0.0
}

/// A place carried into world units.
fn in_world(mapping: &Mapping, place: Place) -> Result<(Point, Cov2), MeasureError> {
    // So near the horizon that a slip could cross it, a distance could be
    // anything. This many standard uncertainties keep clear of that.
    const MARGIN: f64 = 5.0;
    let (x, y) = (MARGIN * place.cov.sigma_x(), MARGIN * place.cov.sigma_y());
    let around = [(x, y), (x, -y), (-x, y), (-x, -y)];
    if !around
        .iter()
        .all(|(x, y)| is_in_view(mapping, place.pixel + Point::new(*x, *y)))
    {
        return Err(MeasureError::OutOfReach);
    }
    // No place is known perfectly, even one a tracker calls exact.
    const LEAST: f64 = 0.01;
    let at = mapping.to_world(place.pixel);
    let cov = mapping.covariance(place.pixel, place.cov + Cov2::round(LEAST));
    if !at.is_finite() || !(cov.xx + cov.xy + cov.yy).is_finite() {
        return Err(MeasureError::OutOfReach);
    }
    Ok((at, cov))
}

/// The same angle, from just above minus half a turn up to half a turn.
fn wrapped(angle: f64) -> f64 {
    PI - (PI - angle).rem_euclid(TAU)
}

/// Undo the jumps of a whole turn in a series of angles, by taking each to be the
/// nearest turn to the one before. Only right if nothing turns more than half
/// way round between neighbours.
pub fn unwound(angles: &[f64]) -> Vec<f64> {
    let mut last = None;
    angles
        .iter()
        .map(|angle| {
            let next = last.map_or(*angle, |l: f64| l + wrapped(angle - l));
            last = Some(next);
            next
        })
        .collect()
}
