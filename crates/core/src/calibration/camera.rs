//! Undoing a tilted camera with a rectangle, and a bulging lens with a straight edge.
//!
//! What they cannot show:
//! - Anything about motion that is not in the plane of the rectangle.
//! - Whether the edge is really straight. A bend of its own is taken for the lens.
//! - A lens that bends the picture in a less simple way than one bulge about the middle.

use super::{Calibration, CalibrationError, Lens, Mapping, Replaced, Scale};
use crate::geom::Point;

/// The fewest places along an edge. Three always fit some bulge, so a slip of the hand would
/// be taken for the lens without a word.
pub const FEWEST_ON_EDGE: usize = 4;

/// The most places along an edge. More would only hide it.
pub(crate) const MOST: usize = 50;

/// Chance hardly ever leaves points this many times further off the line than clicking
/// explains. Then one is out of place, or the edge is not straight.
const CROOKED: f64 = 2.0;

const ABOUT_CROOKED: &str = "The points along the straight edge do not lie on it as well as \
     clicking explains. Check each one, and that the edge is really straight.";
const EDGE_REPLACES_MARKS: &str = "The straight edge now corrects the lens, so the marks between \
     the two ends of the ruler were removed.";
const REPLACES_LINE: &str = "The rectangle takes the place of the length that was set.";
const REPLACES_MARKS: &str = "The rectangle takes the place of the length that was set and of the \
     marks along the ruler.";

/// Four corners in any order as [`Scale::Rectangle`] has them: bottom left, bottom right, top
/// right, top left.
///
/// Which side is the bottom is a guess, so show it or say it. Of the two lines between the
/// middles of opposite sides, the more level one is taken to run along the width. That is
/// right for an upright rectangle and a camera that is held level, however far aside and
/// above it stands. No picture can tell for a rectangle that stands on its tip, or for a
/// camera on its side.
pub fn in_order(corners: [Point; 4]) -> [Point; 4] {
    let middle = corners.iter().fold(Point::default(), |sum, c| sum + *c) * 0.25;
    let turn = |c: &Point| (middle.y - c.y).atan2(c.x - middle.x);
    let mut around = corners;
    around.sort_by(|a, b| turn(a).total_cmp(&turn(b)));
    let [a, b, c, d] = around;
    let slope = |way: Point| way.y.abs() / way.length();
    let first = usize::from(slope(b + c - a - d) > slope(c + d - a - b));
    let height = |side: usize| around[side].y + around[(side + 1) % 4].y;
    let is_lower = height(first) >= height(first + 2);
    around.rotate_left(if is_lower { first } else { first + 2 });
    around
}

/// Whether four corners go round anticlockwise as they are seen, as [`in_order`] gives them.
pub fn go_round(corners: [Point; 4]) -> bool {
    (0..4).all(|k| {
        let [a, b, c] = [0, 1, 2].map(|step| corners[(k + step) % 4]);
        let (on, next) = (b - a, c - b);
        on.x * next.y - on.y * next.x < 0.0
    })
}

impl Calibration {
    /// Set the scale from a rectangle of known size that lies in the plane of the motion. The
    /// width is from the first corner to the second, and the others go on round
    /// anticlockwise. They are never put in another order here, as the user has been told
    /// which side is which; see [`in_order`]. It replaces a line of known length and any marks
    /// along it, as only one scale can count. A straight edge stays.
    ///
    /// The axes count from the bottom of the rectangle, and before from the edge of the
    /// picture. So they turn to run along it, unless a rectangle was in use already.
    pub fn with_rectangle(
        &self,
        corners: [Point; 4],
        (width, height): (f64, f64),
    ) -> Result<Replaced, CalibrationError> {
        let calibration = Self {
            scale: Some(Scale::Rectangle {
                corners,
                width,
                height,
            }),
            marks_between: Vec::new(),
            angle: if self.has_rectangle() {
                self.angle
            } else {
                0.0
            },
            ..self.clone()
        };
        calibration.mapping(corners[0])?;
        let note = match self.scale {
            Some(Scale::Line { .. }) if self.marks_between.is_empty() => Some(REPLACES_LINE),
            Some(Scale::Line { .. }) => Some(REPLACES_MARKS),
            Some(Scale::Rectangle { .. }) | None => None,
        };
        Ok(Replaced { calibration, note })
    }

    pub fn has_rectangle(&self) -> bool {
        matches!(self.scale, Some(Scale::Rectangle { .. }))
    }

    /// Correct the lens with points along a straight edge, as
    /// [`Lens::from_straight_edge`] does. This replaces marks along a ruler, because
    /// they correct the lens too.
    pub fn with_straight_edge(&self, points: &[Point]) -> Option<Replaced> {
        if !(FEWEST_ON_EDGE..=MOST).contains(&points.len()) {
            return None;
        }
        let lens = self.lens.from_straight_edge(points)?;
        let replaces = !self.marks_between.is_empty();
        Some(Replaced {
            calibration: Self {
                lens,
                edge: points.to_vec(),
                marks_between: Vec::new(),
                ..self.clone()
            },
            note: replaces.then_some(EDGE_REPLACES_MARKS),
        })
    }

    /// Take the lens to be perfect again.
    pub fn without_edge(&self) -> Self {
        Self {
            lens: Lens {
                bulge: 0.0,
                ..self.lens
            },
            edge: Vec::new(),
            ..self.clone()
        }
    }

    /// The standard error of the bulge from placing the points along the straight edge, if it
    /// comes from one.
    pub fn bulge_error(&self) -> Option<f64> {
        if self.edge.is_empty() {
            return None;
        }
        // The sum of squares grows by 1 for one standard error either way.
        const STEP: f64 = 0.01;
        let bent = |by: f64| self.bulged(by).lens.bent(&self.edge);
        let grown = (bent(STEP) + bent(-STEP)) / 2.0 - bent(0.0);
        // Points that lie worse than clicking explains say less about the bulge too.
        let worse = self.edge_scatter().filter(|scatter| *scatter > CROOKED);
        Some(worse.unwrap_or(1.0) * STEP / grown.max(f64::MIN_POSITIVE).sqrt())
    }

    /// What to tell the user if the points along the edge do not fit a straight one.
    pub fn about_edge(&self) -> Option<&'static str> {
        (self.edge_scatter()? > CROOKED).then_some(ABOUT_CROOKED)
    }

    /// How far off the straight line the points along the edge still are, against what
    /// clicking explains. `None` with too few points to tell.
    fn edge_scatter(&self) -> Option<f64> {
        // The line takes two of them, and the bulge one.
        let spare = self.edge.len().checked_sub(3).filter(|n| *n > 0)?;
        Some((self.lens.bent(&self.edge) / spare as f64).sqrt())
    }

    /// The same with another bulge, for what an error of it does.
    pub(crate) fn bulged(&self, by: f64) -> Self {
        Self {
            lens: Lens {
                bulge: self.lens.bulge + by,
                ..self.lens
            },
            ..self.clone()
        }
    }
}

/// How many standard errors of a click a place keeps clear of the horizon. So near to it a
/// distance could be anything.
pub(crate) const OFF_HORIZON: f64 = 5.0;

impl Calibration {
    /// Whether the picture shows a place on the measured plane here. Past the horizon of a
    /// tilted one there is none.
    pub(crate) fn shows(&self, pixel: Point) -> bool {
        // Any origin will do to tell.
        !self.has_rectangle()
            || (self.mapping(pixel)).is_ok_and(|mapping| is_in_view(&mapping, pixel))
    }

    /// The same for one that everything is measured from, with room for the error of a click.
    pub(crate) fn can_count_from(&self, pixel: Point) -> bool {
        let far = OFF_HORIZON * self.click_error();
        let around = [(far, far), (far, -far), (-far, far), (-far, -far)];
        around
            .iter()
            .all(|(x, y)| self.shows(pixel + Point::new(*x, *y)))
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

impl Mapping {
    /// What to multiply a size in pixels by, so that the same thing has the same size all over
    /// the plane. Only ratios between places mean anything.
    pub(crate) fn evens(&self, pixel: Point) -> f64 {
        const H: f64 = 0.01;
        let slope = |step: Point| {
            let [on, back] = [pixel + step, pixel - step].map(|at| self.lens.straighten(at));
            (on - back) * (0.5 / H)
        };
        let (dx, dy) = (slope(Point::new(H, 0.0)), slope(Point::new(0.0, H)));
        let lens = (dx.x * dy.y - dx.y * dy.x).abs().sqrt();
        // This goes down as the distance from the camera goes up, as sizes do.
        let flat = self.lens.straighten(pixel);
        let nearness = self.plane.row(2) * nalgebra::Vector3::new(flat.x, flat.y, 1.0);
        lens / nearness.x.abs()
    }

    /// Which ways the axes point in the picture at this place, each one pixel long. In a
    /// tilted view they are not square to each other.
    pub fn axes_at(&self, pixel: Point) -> [Point; 2] {
        let here = self.to_world(pixel);
        let step = here.distance(self.to_world(pixel + Point::new(1.0, 0.0)));
        [Point::new(step, 0.0), Point::new(0.0, step)].map(|by| {
            let way = self.to_pixel(here + by) - pixel;
            way * (1.0 / way.length())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::Noise;

    #[test]
    fn corners_come_into_order_however_they_were_clicked() {
        let right = [(20.0, 90.0), (90.0, 80.0), (85.0, 15.0), (10.0, 25.0)];
        let right = right.map(|(x, y)| Point::new(x, y));
        for order in [[0, 1, 2, 3], [2, 0, 3, 1], [3, 2, 1, 0], [1, 3, 0, 2]] {
            assert_eq!(in_order(order.map(|k| right[k])), right, "{order:?}");
        }
    }

    /// Points along an edge, as a lens with this bulge shows it.
    fn edge(bulge: f64) -> Vec<Point> {
        let lens = Lens {
            bulge,
            ..Lens::perfect(1280, 720)
        };
        (0..6)
            .map(|i| lens.bend(Point::new(150.0 + 200.0 * f64::from(i), 90.0)))
            .collect()
    }

    #[test]
    fn the_error_of_the_bulge_is_how_much_it_scatters_when_clicked_again() {
        let plain = Calibration::pixels(1280, 720);
        let mut rng = Noise::new(3);
        let (mut square, mut stated, mut scatter) = (0.0, 0.0, 0.0);
        const RUNS: u32 = 400;
        for _ in 0..RUNS {
            let mut slip = || Point::new(rng.gaussian(), rng.gaussian()) * plain.click_error();
            let clicked: Vec<Point> = edge(-0.1).into_iter().map(|p| p + slip()).collect();
            let found = plain.with_straight_edge(&clicked).unwrap().calibration;
            square += (found.lens.bulge + 0.1).powi(2) / f64::from(RUNS);
            stated += found.bulge_error().unwrap() / f64::from(RUNS);
            scatter += found.edge_scatter().unwrap().powi(2) / f64::from(RUNS);
        }
        let real = square.sqrt();
        assert!((stated / real - 1.0).abs() < 0.12, "{stated} is not {real}");
        assert!((scatter - 1.0).abs() < 0.15, "{scatter}");
    }

    #[test]
    fn only_one_scale_and_one_lens_correction_are_in_use() {
        let at = Point::new;
        let line = Calibration {
            scale: Some(Scale::Line {
                a: at(100.0, 600.0),
                b: at(500.0, 600.0),
                length: 1.0,
            }),
            angle: 0.2,
            ..Calibration::pixels(1280, 720)
        };
        let corners = [
            at(100.0, 100.0),
            at(500.0, 600.0),
            at(500.0, 90.0),
            at(100.0, 620.0),
        ];
        // It puts nothing in order by itself, as that could swap the sides without a word.
        assert!(line.with_rectangle(corners, (1.0, 1.2)).is_err());
        let corners = in_order(corners);
        let found = line.with_rectangle(corners, (1.0, 1.2)).unwrap();
        assert_eq!(found.note, Some(REPLACES_LINE));
        assert!(found.calibration.has_rectangle());
        assert_eq!(found.calibration.angle, 0.0);
        let edged = found.calibration.with_straight_edge(&edge(-0.1)).unwrap();
        assert!(edged.calibration.has_rectangle() && edged.note.is_none());
        // It counts from the rectangle now, so it stays when that is moved.
        let turned = Calibration {
            angle: 0.3,
            ..edged.calibration
        };
        let again = turned.with_rectangle(corners, (1.0, 1.3)).unwrap();
        assert_eq!((again.calibration.angle, again.note), (0.3, None));
        assert_eq!(again.calibration.edge.len(), 6);
        let without = again.calibration.without_edge();
        assert!(without.edge.is_empty() && without.lens.bulge == 0.0);
    }

    #[test]
    fn axes_run_along_the_rectangle() {
        let see = |x: f64, y: f64| {
            let depth = 4.0 + 0.8 * x - 0.3 * y;
            Point::new(640.0 + 1200.0 * x / depth, 360.0 - 1200.0 * y / depth)
        };
        let corners = [see(0.0, 0.0), see(1.0, 0.0), see(1.0, 0.8), see(0.0, 0.8)];
        let found = Calibration::pixels(1280, 720).with_rectangle(corners, (1.0, 0.8));
        let mapping = found.unwrap().calibration.mapping(corners[0]).unwrap();
        for (way, end) in mapping
            .axes_at(corners[0])
            .iter()
            .zip([corners[1], corners[3]])
        {
            let side = end - corners[0];
            assert!(way.distance(side * (1.0 / side.length())) < 1e-9, "{way:?}");
        }
    }
}
