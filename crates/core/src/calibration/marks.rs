//! A scale from several evenly spaced marks along one ruler.
//!
//! Two ends give one scale for the whole picture. Marks between them also show how the
//! scale changes along the ruler, because a bulging lens and a tilted camera both make
//! even marks look uneven. Both are fitted together, and undone.
//!
//! What marks on one ruler cannot show:
//! - Whether the ruler was as far from the camera as the motion.
//! - Whether a tilt is the camera's, which changes the motion too, or the ruler leaned
//!   by itself. So half of the tilt is undone, and the uncertainty covers the rest.
//! - Whether the camera was turned sideways. The uncertainty assumes that it was
//!   square on to within 3 degrees, as one standard error. Nothing measures this, and
//!   it matters more the further the motion is to the side of the ruler.
//! - How far the camera was zoomed in. Lengths from a ruler that leans, filmed with 3
//!   times zoom or more, are out by more than the uncertainty.
//! - Whether the first or last mark is out of place by a few pixels, which looks like a
//!   bent picture.

mod correction;
mod fit;
mod judge;

use super::{Calibration, CalibrationError, Lens, Mapping, NO_LENGTH, Scale};
use crate::geom::Point;
pub(crate) use correction::Correction;
use correction::DOUBTS;
use judge::{FEWEST, Judged, judge};

/// More than anyone places by hand.
pub(crate) const MOST: usize = 200;
/// How much further from the middle of the picture than any mark the motion may go.
const REACH: f64 = 1.4;

const MARKS_REPLACE_EDGE: &str = "The marks along the ruler now correct the lens, so the \
     straight edge is no longer used.";
const EDGE_STAYS: &str = "The straight edge still corrects the lens. The marks between the two \
     ends of the ruler were not used, because they do not settle a correction of their own.";
/// To show all the time while marks are being placed.
pub const MARKS_ADVICE: &str = "Keep the ruler flat in the plane of the motion, above all if you \
     filmed with zoom, and the camera as square to it as you can. Check the first and last \
     marks up close: a wrong one looks like a bent lens.";
const FURTHER: &str = "The object went much further from the middle of the picture than the marks \
     on the ruler. Lengths there could be wrong by more than their uncertainty.";
const NEARER: &str = "The object went much nearer to the middle of the picture than the marks on \
     the ruler. Lengths there could be wrong by more than their uncertainty. Film with the ruler \
     beside the motion.";
const FEW: &str = "With only five marks on the ruler, a rough click can go unnoticed. More marks \
     are safer.";
const CHECK_ENDS: &str = "Try more marks, along more of the ruler, and check the first and last \
     up close: every length now depends on those two.";
const EDGE_REPLACES_MARKS: &str = "The straight edge now corrects the lens, so the marks between \
     the two ends of the ruler were removed.";

/// A new calibration, and what the user should be told that it replaced.
#[derive(Clone, Debug, PartialEq)]
pub struct Replaced {
    pub calibration: Calibration,
    pub note: Option<&'static str>,
}

impl Calibration {
    /// Set the scale from marks along one ruler, in order, each `spacing` from the
    /// next. Two give a plain scale line. At least five are needed for any more than
    /// that, and [`Calibration::about_marks`] says what came of them.
    ///
    /// Marks that settle a correction replace a straight edge, as both would correct
    /// the lens.
    pub fn with_marks(&self, marks: &[Point], spacing: f64) -> Result<Replaced, CalibrationError> {
        if marks.len() > MOST {
            return Err(CalibrationError::TooManyMarks);
        }
        let [a, between @ .., b] = marks else {
            return Err(CalibrationError::NoLine);
        };
        let ends = Self {
            scale: Some(Scale::Line {
                a: *a,
                b: *b,
                length: spacing * (marks.len() - 1) as f64,
            }),
            marks_between: Vec::new(),
            ..self.clone()
        };
        ends.mapping(*a)?;
        let bulge = 0.0;
        let marked = Self {
            lens: Lens { bulge, ..self.lens },
            marks_between: between.to_vec(),
            ..ends.clone()
        };
        let is_settled = marked.correction()?.is_some();
        let has_edge = self.lens.bulge != 0.0;
        let (calibration, note) = match (has_edge, is_settled) {
            (false, _) => (marked, None),
            (true, true) => (marked, Some(MARKS_REPLACE_EDGE)),
            (true, false) if between.is_empty() => (ends, None),
            (true, false) => (ends, Some(EDGE_STAYS)),
        };
        Ok(Replaced { calibration, note })
    }

    /// Correct the lens with points along a straight edge, as
    /// [`Lens::from_straight_edge`] does. This replaces marks along a ruler, because
    /// they correct the lens too.
    pub fn with_straight_edge(&self, points: &[Point]) -> Option<Replaced> {
        let lens = self.lens.from_straight_edge(points)?;
        let replaces = !self.marks_between.is_empty();
        Some(Replaced {
            calibration: Self {
                lens,
                marks_between: Vec::new(),
                ..self.clone()
            },
            note: replaces.then_some(EDGE_REPLACES_MARKS),
        })
    }

    fn judged(&self) -> Result<Option<Judged>, CalibrationError> {
        if self.marks_between.is_empty() {
            return Ok(None);
        }
        let Some(Scale::Line { a, b, length }) = self.scale else {
            return Err(CalibrationError::LooseMarks);
        };
        if self.lens.bulge != 0.0 || self.marks_between.len() + 2 > MOST {
            return Err(CalibrationError::LooseMarks);
        }
        if !(length.is_finite() && length > 0.0) {
            return Err(CalibrationError::BadLength);
        }
        if a.distance(b) < NO_LENGTH {
            return Err(CalibrationError::NoLine);
        }
        let marks: Vec<Point> = [a]
            .into_iter()
            .chain(self.marks_between.clone())
            .chain([b])
            .collect();
        judge(self.lens, &marks).map(Some)
    }

    /// The correction that marks along the ruler give, if there are any that settle one.
    pub(crate) fn correction(&self) -> Result<Option<Correction>, CalibrationError> {
        Ok(match self.judged()? {
            Some(Judged::Corrected(correction)) => Some(*correction),
            _ => None,
        })
    }

    /// The mapping for a correction, with each doubt that many standard errors out.
    pub(crate) fn corrected(
        &self,
        correction: &Correction,
        doubts: &[f64; DOUBTS],
        origin: Point,
    ) -> Result<Mapping, CalibrationError> {
        let Some(Scale::Line { length, .. }) = self.scale else {
            return Err(CalibrationError::LooseMarks);
        };
        let (lens, plane) = correction.plane(self.lens, length, doubts);
        let bent = Self {
            lens,
            ..self.clone()
        };
        bent.on_plane(plane, origin)
    }

    /// The share by which any length along the ruler may be out, if its marks settle a
    /// correction. To the side of the ruler it can be ten times that.
    pub(crate) fn along_marks_uncertainty(&self) -> Option<f64> {
        let correction = self.correction().ok()??;
        Some(correction.error(self.lens))
    }

    /// What the marks between the ends of the ruler showed, for the user.
    pub fn about_marks(&self) -> Option<String> {
        const UNEVEN: &str =
            "The marks on the ruler are spaced more unevenly than clicking explains";
        let percent =
            |share: f64| format!("by about {:.1} % from one part to another", 100.0 * share);
        match self.judged().ok()?? {
            Judged::Corrected(correction) => {
                let uneven = correction.uneven.map(|share| {
                    format!(
                        "{UNEVEN}, {}. Lengths are corrected as far as the marks can tell. A \
                         first or last mark that is out of place looks the same, so check those \
                         two. If the ruler leaned towards or away from the camera and you \
                         filmed with zoom, lengths could be wrong by more than their uncertainty.",
                        percent(share)
                    )
                });
                let is_few = self.marks_between.len() + 2 == FEWEST;
                let notes = [uneven, is_few.then(|| FEW.to_owned())];
                let notes: Vec<String> = notes.into_iter().flatten().collect();
                (!notes.is_empty()).then(|| notes.join(" "))
            }
            Judged::Ends { more: 0, uneven } => Some(match uneven {
                Some(share) => format!(
                    "{UNEVEN}, {}, but they do not settle how to correct it. Only the two ends \
                     were used, so lengths could be out by about as much. {CHECK_ENDS}",
                    percent(share)
                ),
                None => format!(
                    "The marks on the ruler do not settle whether the picture is bent or tilted, \
                     so only the two ends were used. {CHECK_ENDS}"
                ),
            }),
            Judged::Ends { more, .. } => {
                let more = if more == 1 {
                    "One more mark is"
                } else {
                    "Two more marks are"
                };
                Some(format!(
                    "Only the two ends of the ruler were used. {more} needed to tell whether the \
                     picture is bent or tilted."
                ))
            }
        }
    }

    /// What to tell the user if any place is so much further out or in than the marks that
    /// they say little about the picture there.
    pub(crate) fn beyond_marks(
        &self,
        places: &mut dyn Iterator<Item = Point>,
    ) -> Option<&'static str> {
        self.correction().ok()??;
        let Some(Scale::Line { a, b, .. }) = self.scale else {
            return None;
        };
        // A bulge grows with the square of the distance from the middle.
        let out = |p: Point| p.distance(self.lens.centre).powi(2);
        let marks = || self.marks_between.iter().copied().chain([a, b]).map(out);
        let furthest = marks().fold(0.0, f64::max);
        let nearest = marks().fold(f64::INFINITY, f64::min);
        places.map(out).find_map(|place| {
            if place > REACH * REACH * furthest {
                Some(FURTHER)
            } else if nearest - place > furthest - nearest {
                Some(NEARER)
            } else {
                None
            }
        })
    }
}
