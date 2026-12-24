//! Undoing what a tilted camera and a bulging lens do to the picture.

use super::{Session, Step};
use crate::model::Unit;
use tracker_core::calibration::{Calibration, Lens, Mapping, Scale};
use tracker_core::geom::Point;
use tracker_core::measure::Ruler;
use tracker_core::project::Project;

/// Undo has to tell this one apart.
pub(super) const SET_RECTANGLE: &str = "tilted camera";

const WAIT: &str = "Wait until tracking has finished, or stop it first.";
const ZERO_UNSEEN: &str = "The zero point of the axes is not on the flat surface that this \
     rectangle shows, so nothing could be measured from it. Check the corners, or move the \
     zero point first.";
const SAYS_LITTLE: &str = "This edge says too little about the lens. Choose one that is really \
     straight, long, and near a side of the picture instead of through its middle. Click along \
     all of it.";

/// How many standard errors make a 95 % interval.
pub(super) const WIDE: f64 = 1.96;

/// How near to level or upright is taken to mean just that, in radians.
const NEARLY: f64 = 0.04;

/// What a rectangle would do to the measurements.
#[derive(Clone, Debug)]
pub struct Straightened {
    pub calibration: Calibration,
    /// From the bottom left corner, along the bottom side.
    pub mapping: Mapping,
    /// How far out lengths could be from placing the corners, as 95 % intervals: in the
    /// middle, and at the worst corner.
    pub errors: [f64; 2],
}

/// What a straight edge would do to them.
#[derive(Clone, Debug)]
pub struct Unbent {
    pub calibration: Calibration,
    /// In pixels, from the bottom left of the picture.
    pub mapping: Mapping,
    /// What it takes the place of.
    pub note: Option<&'static str>,
    /// How far out lengths at the corners of the picture could still be, against those in
    /// its middle, as a 95 % interval.
    pub error: f64,
    /// The edge is as straight as clicks can show.
    pub is_straight: bool,
}

/// Four corners clicked in any order: bottom left, bottom right, top right, top left.
pub fn in_order(corners: [Point; 4]) -> [Point; 4] {
    let middle = corners.iter().fold(Point::default(), |sum, c| sum + *c) * 0.25;
    let turn = |c: &Point| (middle.y - c.y).atan2(c.x - middle.x);
    let mut around = corners;
    around.sort_by(|a, b| turn(a).total_cmp(&turn(b)));
    let height = |i: &usize| around[*i].y + around[(i + 1) % 4].y;
    // The lowest side is the bottom one.
    let bottom = (0..4).max_by(|a, b| height(a).total_cmp(&height(b)));
    around.rotate_left(bottom.unwrap_or(0));
    around
}

impl Session {
    /// What a rectangle of this real width and height would do. Its corners are as
    /// [`in_order`] gives them, and everything is measured in its unit.
    pub fn straightened(
        &self,
        corners: [Point; 4],
        (width, height): (f64, f64),
        unit: Unit,
    ) -> Result<Straightened, String> {
        let now = &self.project().calibration;
        let calibration = Calibration {
            scale: Some(Scale::Rectangle {
                corners,
                width,
                height,
            }),
            marks_between: Vec::new(),
            // It counts from the bottom side, and before from the edge of the picture.
            angle: if self.has_rectangle() { now.angle } else { 0.0 },
            unit: unit.symbol().into(),
            ..now.clone()
        };
        let ruler = self.ruler(&calibration)?;
        let mapping = self.level(&calibration, corners[0])?;
        let error = |at| {
            let error = ruler.scale_error_at(at).unwrap_or(f64::INFINITY);
            WIDE * error
        };
        let middle = mapping.to_pixel(Point::new(width / 2.0, height / 2.0));
        let errors = [
            error(middle),
            corners.map(error).into_iter().fold(0.0, f64::max),
        ];
        Ok(Straightened {
            calibration,
            mapping,
            errors,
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
        self.correct(SET_RECTANGLE, found.calibration)
    }

    pub fn has_rectangle(&self) -> bool {
        let scale = self.project().calibration.scale;
        matches!(scale, Some(Scale::Rectangle { .. }))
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
    pub fn unbent(&self, edge: &[Point]) -> Result<Unbent, String> {
        let now = &self.project().calibration;
        let found = now.with_straight_edge(edge).ok_or(SAYS_LITTLE)?;
        let lens = found.calibration.lens;
        let sigma = bulge_error(lens, edge, now.click_error()).ok_or(SAYS_LITTLE)?;
        self.ruler(&found.calibration)?;
        let flat = Calibration {
            lens,
            ..Calibration::pixels(self.clip.width, self.clip.height)
        };
        let corner = Point::new(0.0, self.clip.height as f64);
        // How fast the size of things at the corner changes with the bulge.
        let slope = 1.0 / (1.0 - lens.bulge) + 2.0 / (1.0 + lens.bulge);
        Ok(Unbent {
            calibration: found.calibration,
            mapping: self.level(&flat, corner)?,
            note: found.note,
            error: WIDE * sigma * slope,
            is_straight: lens.bulge.abs() < WIDE * sigma,
        })
    }

    pub fn set_edge(&mut self, edge: &[Point]) -> Result<(), String> {
        let found = self.unbent(edge)?;
        self.correct("bent edges", found.calibration)
    }

    pub fn has_edge(&self) -> bool {
        self.project().calibration.lens.bulge != 0.0
    }

    pub fn remove_edge(&mut self) -> Result<(), String> {
        let now = self.project().calibration.clone();
        let lens = Lens {
            bulge: 0.0,
            ..now.lens
        };
        self.correct("removing the lens correction", Calibration { lens, ..now })
    }

    pub(super) fn correct(
        &mut self,
        label: &'static str,
        calibration: Calibration,
    ) -> Result<(), String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        self.edit(label, |project| project.calibration = calibration);
        self.put_away();
        if self.step == Step::Length && self.is_done(Step::Length) {
            self.leave_length();
        }
        Ok(())
    }

    /// For a calibration that is not in use yet, or why it cannot be.
    pub(super) fn ruler(&self, calibration: &Calibration) -> Result<Ruler, String> {
        let project = self.project();
        let zero = project.zero().place;
        let ruler = Ruler::new(&self.bare(calibration, zero)).map_err(|why| why.to_string())?;
        let has_zero = project
            .objects
            .iter()
            .any(|object| !object.marks.is_empty())
            || calibration.origin.is_some();
        if has_zero && ruler.scale_error_at(zero).is_none() {
            return Err(ZERO_UNSEEN.into());
        }
        Ok(ruler)
    }

    /// From this place and along the bottom, wherever the axes are.
    pub(super) fn level(&self, calibration: &Calibration, from: Point) -> Result<Mapping, String> {
        let mut project = self.bare(calibration, from);
        project.calibration.angle = 0.0;
        project.mapping().map_err(|why| why.to_string())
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

    /// Which ways the axes point in the picture, from zero, each one pixel long.
    pub fn axes(&self) -> [Point; 2] {
        let project = self.project();
        let zero = project.zero().place;
        let flat = [Point::new(1.0, 0.0), Point::new(0.0, -1.0)];
        let Ok(mapping) = project.mapping() else {
            return flat;
        };
        let here = mapping.to_world(zero);
        let step = here.distance(mapping.to_world(zero + flat[0]));
        [Point::new(step, 0.0), Point::new(0.0, step)].map(|by| {
            let way = mapping.to_pixel(here + by) - zero;
            way * (1.0 / way.length())
        })
    }

    /// Turn the axes so that x points at this place. `snaps` is whether nearly level
    /// means level.
    pub fn point_axes_at(&mut self, to: Point, snaps: bool) {
        let project = self.project();
        let zero = project.zero().place;
        let way = to - zero;
        let Some(mapping) = project.mapping().ok().filter(|_| way.length() > 0.0) else {
            return;
        };
        let step = zero + way * (1.0 / way.length());
        let way = mapping.to_world(step) - mapping.to_world(zero);
        let angle = project.calibration.angle + way.y.atan2(way.x);
        let quarter = std::f64::consts::FRAC_PI_2;
        let nearest = (angle / quarter).round() * quarter;
        let angle = if snaps && (angle - nearest).abs() < NEARLY {
            nearest
        } else {
            angle
        };
        // Within half a turn either way.
        self.turn_axes(angle.sin().atan2(angle.cos()));
    }
}

/// The standard error of the bulge from placing the points by hand, each this far out.
fn bulge_error(lens: Lens, edge: &[Point], click: f64) -> Option<f64> {
    const NUDGE: f64 = 0.25;
    let mut square = 0.0;
    for moved in 0..edge.len() {
        for by in [Point::new(NUDGE, 0.0), Point::new(0.0, NUDGE)] {
            let bulge = |by: Point| {
                let mut edge = edge.to_vec();
                edge[moved] = edge[moved] + by;
                Some(lens.from_straight_edge(&edge)?.bulge)
            };
            let change = bulge(by)? - bulge(by * -1.0)?;
            square += (change * click / (2.0 * NUDGE)).powi(2);
        }
    }
    Some(square.sqrt())
}
