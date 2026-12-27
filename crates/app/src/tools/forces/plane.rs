//! Where the forces of a frame go in the picture.
//!
//! They are laid out on the plane that is measured, with its axes, and from there into the
//! picture. So a right angle between two forces is one on the real surface, also if the
//! camera saw that at a slant.

use super::model::{Diagram, Force, SIZES};
use super::sum::{Part, Sum};
use crate::model::Session;
use tracker_core::calibration::Mapping;
use tracker_core::geom::Point;
use tracker_core::measure::is_in_view;

/// So many pixels away the end of an arrow is no use, and too far to draw to.
const FAR: f64 = 1e5;

/// Shorter than this, in pixels of the video, it is a slip, and nobody sees which way it
/// points.
pub const SHORT: f64 = 4.0;

const UNSEEN: &str = "The picture shows nothing of the flat surface of the rectangle there. \
                      Choose a place on that surface.";

/// The plane that is measured, about the place where the forces start.
#[derive(Clone)]
pub struct Plane {
    mapping: Mapping,
    /// The start in the picture.
    from: Point,
    /// The start on the plane.
    pub start: Point,
    /// How long a pixel is on the plane, at the start.
    pub pixel: f64,
    /// How far the axes are turned, in radians.
    angle: f64,
    is_bent: bool,
}

impl Plane {
    pub fn at(session: &Session, from: Point) -> Result<Self, String> {
        let mapping = session.project().mapping().map_err(|why| why.to_string())?;
        let side = |by: Point| mapping.to_world(from + by) - mapping.to_world(from - by);
        let (right, down) = (side(Point::new(0.5, 0.0)), side(Point::new(0.0, 0.5)));
        let pixel = (right.x * down.y - right.y * down.x).abs().sqrt();
        let start = mapping.to_world(from);
        let calibration = &session.project().calibration;
        let plane = Self {
            start,
            pixel,
            from,
            angle: calibration.angle,
            is_bent: calibration.lens.bulge != 0.0,
            mapping,
        };
        let is_right = pixel.is_finite() && pixel > 0.0 && plane.seen(start, pixel).is_some();
        is_right.then_some(plane).ok_or(UNSEEN.into())
    }

    /// Where a place on the plane is in the picture, if the picture shows it at all. `step`
    /// sets how exact this has to be.
    fn seen(&self, at: Point, step: f64) -> Option<Point> {
        let pixel = self.mapping.to_pixel(at);
        // Past the horizon, or where a lens folds the picture, there are numbers as well, but
        // they lead somewhere else.
        let is_right = pixel.is_finite()
            && pixel.distance(self.from) <= FAR
            && is_in_view(&self.mapping, pixel)
            && self.mapping.to_world(pixel).distance(at) <= 1e-3 * step;
        is_right.then_some(pixel)
    }

    /// The way through the picture from one place on the plane to another.
    fn way(&self, from: Point, to: Point) -> Option<Vec<Point>> {
        // A tilted camera leaves straight lines straight, and a lens does not.
        let parts = if self.is_bent { 16 } else { 1 };
        let by = to - from;
        let step = by.length().max(self.pixel);
        let place = |n: usize| self.seen(from + by * (n as f64 / parts as f64), step);
        (0..=parts).map(place).collect()
    }

    /// What a force of 1 is drawn as, times `size`.
    fn vector(&self, force: &Force, length: f64) -> Point {
        let way = force.turn.to_radians() - self.angle;
        Point::new(force.size * length * self.pixel, 0.0).rotated(way)
    }

    /// The size and the turn of a force that is drawn from `tail`, on the plane, to `tip`, in
    /// the picture. Nothing if that is too short to be meant.
    pub fn read(&self, tail: Point, tip: Point, length: f64) -> Result<Option<(f64, f64)>, String> {
        if !is_in_view(&self.mapping, tip) {
            return Err(UNSEEN.into());
        }
        let by = (self.mapping.to_world(tip) - tail).rotated(self.angle);
        let pixels = by.length() / self.pixel;
        if !pixels.is_finite() || pixels < SHORT {
            return Ok(None);
        }
        // No finer than what a pixel is worth, as more digits mean nothing.
        let size = to_place(pixels / length, 1.0 / length);
        let turn = to_place(by.y.atan2(by.x).to_degrees(), (1.0 / pixels).to_degrees());
        let turn = turn.rem_euclid(360.0);
        if !SIZES.contains(&size) {
            return Err("At this scale that size is out of range. Change the scale first.".into());
        }
        Ok(Some((size, if turn >= 360.0 { 0.0 } else { turn })))
    }
}

/// Round to the largest power of ten that is no more than `step`.
fn to_place(value: f64, step: f64) -> f64 {
    let places = -(step.log10().floor() as i32);
    if (0..=15).contains(&places) {
        // Dividing by the power would leave digits that nobody chose.
        let text = format!("{value:.0$}", places as usize);
        return text.parse().unwrap_or(value);
    }
    let unit = 10f64.powi(-places);
    if places < 0 {
        (value / unit).round() * unit
    } else {
        value
    }
}

/// One force as a frame shows it.
#[derive(Clone)]
pub struct Shown {
    pub force: Force,
    /// Where it starts on the plane.
    pub tail: Point,
    /// From its start to its tip in the picture. A lens that bends the picture bends it too.
    /// `None` if some of it would be where the picture shows nothing of the plane.
    pub way: Option<Vec<Point>>,
}

/// The diagram as a frame shows it, worked out once and not at every look.
pub struct View {
    pub diagram: Diagram,
    pub frame: usize,
    /// Nothing without forces.
    pub from: Option<Point>,
    pub plane: Option<Result<Plane, String>>,
    pub shown: Vec<Shown>,
    /// Or why they cannot be added.
    pub sum: Result<Sum, String>,
    pub sum_way: Option<Vec<Point>>,
    /// Where the next one starts on the plane.
    pub next: Point,
    pub length: f64,
}

impl View {
    pub fn of(session: &Session, frame: usize) -> Result<Self, String> {
        let diagram = Diagram::of(session)?;
        Ok(Self::with(session, diagram, frame))
    }

    pub fn with(session: &Session, diagram: Diagram, frame: usize) -> Self {
        let length = diagram.length(session);
        let forces: Vec<Force> = diagram.in_frame(frame).cloned().collect();
        let from = diagram.start_at(frame).filter(|_| !forces.is_empty());
        let plane = from.map(|from| Plane::at(session, from));
        let sound = plane.as_ref().and_then(|plane| plane.as_ref().ok());
        let start = sound.map_or(Point::default(), |plane| plane.start);
        let (mut end, mut next) = (start, start);
        let mut shown = Vec::new();
        let sum = sum(session, &forces);
        for force in forces {
            let by = sound.map_or(Point::default(), |plane| plane.vector(&force, length));
            shown.push(Shown {
                force,
                tail: next,
                way: sound.and_then(|plane| plane.way(next, next + by)),
            });
            end = end + by;
            if diagram.tip_to_tail {
                next = end;
            }
        }
        // Forces that balance leave a few last digits, which are no arrow.
        let is_something = sum.as_ref().is_ok_and(|sum| sum.size.value > 0.0);
        let sum_way = sound.filter(|_| is_something);
        let sum_way = sum_way.and_then(|plane| plane.way(start, end));
        Self {
            frame,
            from,
            plane,
            shown,
            sum,
            sum_way,
            next,
            length,
            diagram,
        }
    }

    /// Where the next one starts in the picture, if there is a diagram to add it to.
    pub fn next_seen(&self) -> Option<Point> {
        let plane = self.plane.as_ref()?.as_ref().ok()?;
        plane.seen(self.next, plane.pixel)
    }

    pub fn shows_sum(&self) -> bool {
        !self.diagram.hides_sum && self.shown.len() > 1
    }

    /// Everything that is drawn, or nothing if some of it cannot be.
    fn ways(&self) -> Option<Vec<&Vec<Point>>> {
        let mut ways: Vec<_> = self.shown.iter().map(|one| one.way.as_ref()).collect();
        if self.shows_sum() && self.sum.as_ref().is_ok_and(|sum| sum.size.value > 0.0) {
            ways.push(self.sum_way.as_ref());
        }
        ways.into_iter().collect()
    }

    /// Whether the picture has room for all of it.
    pub fn fits(&self, session: &Session) -> bool {
        let is_inside = |at: &Point| super::model::on_picture(session, *at) == *at;
        let inside = |ways: Vec<&Vec<Point>>| ways.into_iter().flatten().all(is_inside);
        self.ways().is_some_and(inside)
    }
}

/// How long an arrow is in the picture.
pub fn reach(way: &[Point]) -> f64 {
    way.windows(2).map(|pair| pair[0].distance(pair[1])).sum()
}

fn sum(session: &Session, forces: &[Force]) -> Result<Sum, String> {
    if let Some(first) = forces.first()
        && let Some(other) = forces.iter().find(|force| force.unit != first.unit)
    {
        return Err(format!(
            "There is no sum, as {} is in {} and {} is in {}. Give all of them the same unit.",
            first.name, first.unit, other.name, other.unit
        ));
    }
    let part = |force: &Force| -> Part {
        let way = force.direction(session).to_radians();
        (force.size, force.half, way)
    };
    let parts: Vec<Part> = forces.iter().map(part).collect();
    Ok(Sum::of(&parts))
}
