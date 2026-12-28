//! Brightness along a line drawn on the picture.

use super::colour::{Encoding, Light, Mean, stored};
use crate::calibration::{Calibration, Mapping};
use crate::geom::Point;
use crate::image::Yuv;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A line at any angle, in pixels. Brightness is averaged across `width`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub from: Point,
    pub to: Point,
    pub width: f64,
}

impl Line {
    /// Shorter than this, in pixels, a line is a slip and has nothing to read.
    const SHORTEST: f64 = 2.0;

    /// How wide a new line is. Averaging over a few pixels takes away much of the noise.
    pub const USUAL_WIDTH: f64 = 5.0;

    /// The widest there can be on a picture of this size.
    pub fn widest((width, height): (usize, usize)) -> f64 {
        width.min(height).max(1) as f64
    }

    /// As somebody drew it. A place at the very edge of the screen's picture can be a hair
    /// outside. `None` if it is a slip.
    pub fn drawn(from: Point, to: Point, width: f64, size: (usize, usize)) -> Option<Self> {
        let (w, h) = (size.0 as f64, size.1 as f64);
        let inside = |p: Point| Point::new(p.x.clamp(0.0, w), p.y.clamp(0.0, h));
        let line = Self {
            from: inside(from),
            to: inside(to),
            width: width.clamp(1.0, Self::widest(size)),
        };
        (line.from.distance(line.to) >= Self::SHORTEST).then_some(line)
    }

    /// Whether it lies on a picture of this size. Lines come from files too.
    pub fn is_on_picture(&self, size: (usize, usize)) -> bool {
        let (w, h) = (size.0 as f64, size.1 as f64);
        let inside = |p: Point| (0.0..=w).contains(&p.x) && (0.0..=h).contains(&p.y);
        let widths = 1.0..=Self::widest(size);
        inside(self.from) && inside(self.to) && widths.contains(&self.width)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProfilePoint {
    /// From the start of the line, in the calibration's unit.
    pub distance: f64,
    pub pixel: Point,
    pub light: Light,
    /// Share of the brightness, 0 to 1, that comes from overexposed pixels. The
    /// true brightness is then higher than shown.
    pub clipped: f64,
    /// Share of the brightness, 0 to 1, that comes from black pixels. Light too faint for
    /// the camera is missing there.
    pub black: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// About one pixel apart.
    pub points: Vec<ProfilePoint>,
    /// Things to know before trusting the numbers. The first says what brightness is.
    pub notes: Vec<String>,
}

impl Profile {
    /// The point before a distance, and the part of the way from there to the next one.
    fn around(&self, distance: f64) -> Option<(&ProfilePoint, &ProfilePoint, f64)> {
        let after = self.points.partition_point(|p| p.distance < distance);
        let after = after.clamp(1, self.points.len().checked_sub(1)?.max(1));
        let (a, b) = (self.points.get(after - 1)?, self.points.get(after)?);
        Some((a, b, (distance - a.distance) / (b.distance - a.distance)))
    }

    /// Where on the picture this distance along the line is.
    pub fn pixel_at(&self, distance: f64) -> Option<Point> {
        let (a, b, part) = self.around(distance)?;
        Some(a.pixel + (b.pixel - a.pixel) * part)
    }

    /// The light at this distance, between two points where need be. `None` past the ends.
    pub fn light_at(&self, distance: f64) -> Option<Light> {
        let (a, b, part) = self.around(distance)?;
        let mix = |a: f64, b: f64| a + (b - a) * part;
        (0.0..=1.0).contains(&part).then(|| Light {
            red: mix(a.light.red, b.light.red),
            green: mix(a.light.green, b.light.green),
            blue: mix(a.light.blue, b.light.blue),
            overall: mix(a.light.overall, b.light.overall),
        })
    }
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum LineError {
    #[error("The line is too short. Draw it at least two pixels long.")]
    TooShort,
    #[error("The line must start and end inside the picture.")]
    Outside,
    #[error("The width must be at least 1 pixel and no more than the picture.")]
    BadWidth,
    #[error(
        "The line goes past the horizon of the rectangle that sets the scale. Draw it shorter."
    )]
    NoScale,
}

/// Read the brightness along a line, between pixels where need be.
pub fn profile(
    image: &Yuv,
    encoding: Encoding,
    line: &Line,
    mapping: &Mapping,
) -> Result<Profile, LineError> {
    let samples = Samples::along(image, line)?;
    let mut points = Vec::with_capacity(samples.steps + 1);
    let (mut distance, mut last, mut missed) = (0.0, mapping.to_world(line.from), false);
    for step in 0..=samples.steps {
        let pixel = samples.middle(step);
        // Adding short steps stays right where a lens or a tilt changes the scale.
        let world = mapping.to_world(pixel);
        distance += world.distance(last);
        last = world;
        if !distance.is_finite() || !is_in_view(mapping, pixel) {
            return Err(LineError::NoScale);
        }
        let mut mean = Mean::default();
        for across in 0..samples.across {
            missed |= !add(&mut mean, image, encoding, samples.at(step, across));
        }
        let (light, clipped, black) = mean.finish(encoding).ok_or(LineError::Outside)?;
        points.push(ProfilePoint {
            distance,
            pixel,
            light,
            clipped,
            black,
        });
    }
    let notes = notes(&points, encoding, missed);
    Ok(Profile { points, notes })
}

/// As [`profile`], with distances in pixels of the video whatever scale is set. A spectrum
/// does not lie in the plane that is measured, so its lengths there mean nothing.
pub fn profile_in_pixels(
    image: &Yuv,
    encoding: Encoding,
    line: &Line,
) -> Result<Profile, LineError> {
    let pixels = Calibration::pixels(image.width, image.height);
    let mapping = pixels.mapping(Point::new(0.0, 0.0));
    let mapping = mapping.map_err(|_| LineError::NoScale)?;
    profile(image, encoding, line, &mapping)
}

/// Whether the plane of motion is seen at this pixel. Past its horizon a tilted
/// view still gives positions, but they are behind the camera and mirrored.
fn is_in_view(mapping: &Mapping, pixel: Point) -> bool {
    const NEAR: f64 = 0.01;
    let change = |step: Point| mapping.to_world(pixel + step) - mapping.to_world(pixel - step);
    let (right, down) = (change(Point::new(NEAR, 0.0)), change(Point::new(0.0, NEAR)));
    // Pixels count downwards and lengths upwards, so the turn is clockwise.
    right.x * down.y - right.y * down.x < 0.0
}

/// Where to read the picture: a grid no coarser than its pixels.
struct Samples {
    from: Point,
    steps: usize,
    step: Point,
    across: usize,
    aside: Point,
}

impl Samples {
    fn along(image: &Yuv, line: &Line) -> Result<Self, LineError> {
        let (w, h) = (image.width as f64, image.height as f64);
        let inside = |p: Point| (0.0..=w).contains(&p.x) && (0.0..=h).contains(&p.y);
        if !inside(line.from) || !inside(line.to) {
            return Err(LineError::Outside);
        }
        if !(1.0..=w.hypot(h)).contains(&line.width) {
            return Err(LineError::BadWidth);
        }
        let whole = line.to - line.from;
        let length = whole.length();
        if length < 2.0 {
            return Err(LineError::TooShort);
        }
        let (steps, across) = (length.ceil(), line.width.ceil());
        let sideways = Point::new(-whole.y, whole.x) * (1.0 / length);
        Ok(Self {
            from: line.from,
            steps: steps as usize,
            step: whole * (1.0 / steps),
            across: across as usize,
            aside: sideways * (line.width / across),
        })
    }

    fn middle(&self, step: usize) -> Point {
        self.from + self.step * step as f64
    }

    fn at(&self, step: usize, across: usize) -> Point {
        let off = across as f64 - (self.across - 1) as f64 / 2.0;
        self.middle(step) + self.aside * off
    }
}

/// Add the brightness at a point, shared between the four pixels around it.
/// False if the point is outside the picture.
fn add(mean: &mut Mean, image: &Yuv, encoding: Encoding, p: Point) -> bool {
    let (w, h) = (image.width as f64, image.height as f64);
    if !(0.0..=w).contains(&p.x) || !(0.0..=h).contains(&p.y) {
        return false;
    }
    // Pixel centres are at halves.
    let (x, y) = (p.x - 0.5, p.y - 0.5);
    let (left, top) = (x.floor(), y.floor());
    for (i, wx) in [(left, 1.0 - (x - left)), (left + 1.0, x - left)] {
        for (j, wy) in [(top, 1.0 - (y - top)), (top + 1.0, y - top)] {
            let real = (0.0..w).contains(&i) && (0.0..h).contains(&j);
            // In the outer half of an edge pixel there is only that pixel to read.
            if real && wx * wy > 0.0 {
                mean.add(stored(image, i as usize, j as usize), wx * wy, encoding);
            }
        }
    }
    true
}

fn notes(points: &[ProfilePoint], encoding: Encoding, missed: bool) -> Vec<String> {
    let mut notes = vec![format!(
        "Brightness is the value stored in the video, 0 to 255, read as {encoding}. It does not \
         rise in proportion to the light."
    )];
    let clipped = points.iter().filter(|p| p.clipped > 0.0).count();
    if clipped > 0 {
        notes.push(format!(
            "{clipped} of {} points include overexposed pixels, so they were really brighter \
             than shown. Film again with less exposure.",
            points.len()
        ));
    }
    let black = points.iter().filter(|p| p.black > 0.0).count();
    if black > 0 {
        notes.push(format!(
            "{black} of {} points include black pixels, where faint light does not show.",
            points.len()
        ));
    }
    if missed {
        notes.push(
            "Part of the line's width is outside the picture. Only the part inside was averaged."
                .into(),
        );
    }
    notes
}
