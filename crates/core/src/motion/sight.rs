//! Where a place in real units is in the picture.

use crate::calibration::{CalibrationError, Mapping, Scale};
use crate::geom::Point;
use crate::project::{Clip, Project, is_near};

pub struct Sight<'a> {
    clip: &'a Clip,
    mapping: Mapping,
    /// The length of one pixel, where the scale was placed.
    pub pixel: f64,
    /// Which way round the picture is there.
    facing: f64,
}

impl<'a> Sight<'a> {
    pub fn new(project: &'a Project) -> Result<Self, CalibrationError> {
        let mapping = project.mapping()?;
        let clip = &project.clip;
        let middle = |points: &[Point]| {
            let sum = points.iter().fold(Point::default(), |a, p| a + *p);
            sum * (1.0 / points.len() as f64)
        };
        // A tilted camera can have its horizon in the middle of the picture, but never
        // within the scale.
        let near = match project.calibration.scale {
            Some(Scale::Rectangle { corners, .. }) => middle(&corners),
            Some(Scale::Line { a, b, .. }) => middle(&[a, b]),
            None => Point::new(clip.width as f64 / 2.0, clip.height as f64 / 2.0),
        };
        let area = turned(&mapping, near);
        Ok(Self {
            clip,
            mapping,
            pixel: area.abs().sqrt(),
            facing: area.signum(),
        })
    }

    /// `None` where a camera with this scale and lens would not see it, or far outside
    /// the picture. Working back from a place always gives some pixel, right or not.
    pub fn pixel_of(&self, place: Point) -> Option<Point> {
        let pixel = self.mapping.to_pixel(place);
        let back = self.mapping.to_world(pixel);
        // Beyond the edge of what a lens shows, the way there and back differ. Beyond a
        // horizon they agree, but everything there is mirrored.
        let close = 1e-3 * self.pixel + 1e-9 * place.length();
        let seen = is_near(pixel, self.clip)
            && back.distance(place) <= close
            && turned(&self.mapping, pixel) * self.facing > 0.0;
        seen.then_some(pixel)
    }
}

/// The area that one pixel covers, below zero as `y` runs down in a picture.
fn turned(mapping: &Mapping, pixel: Point) -> f64 {
    let step = |x, y| {
        let (to, from) = (pixel + Point::new(x, y), pixel - Point::new(x, y));
        mapping.to_world(to) - mapping.to_world(from)
    };
    let (right, down) = (step(0.5, 0.0), step(0.0, 0.5));
    right.x * down.y - right.y * down.x
}
