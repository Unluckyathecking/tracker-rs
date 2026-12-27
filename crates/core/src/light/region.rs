//! Brightness inside a shape.

use super::colour::{Encoding, Light, Mean, stored};
use crate::geom::Point;
use crate::image::Yuv;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A shape on the picture, in pixels. It holds the pixels whose centres are
/// inside it, so each pixel counts once or not at all.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Region {
    /// Any two opposite corners.
    Rectangle {
        a: Point,
        b: Point,
    },
    Circle {
        centre: Point,
        radius: f64,
    },
    /// The ellipse that fills an upright box with these two opposite corners.
    Ellipse {
        a: Point,
        b: Point,
    },
    /// Corners in order. The last joins the first. Where the outline crosses
    /// itself, a part it goes round twice is outside.
    Polygon(Vec<Point>),
}

/// Brightness of a region in one picture.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub mean: Light,
    /// Standard deviation from pixel to pixel. It describes the region, and is
    /// not the uncertainty of the mean.
    pub spread: Light,
    /// Pixels read.
    pub pixels: usize,
    /// How many of them are overexposed. If any are, the true mean is higher.
    pub clipped: usize,
    /// How many of them are black. Light too faint for the camera is missing there.
    pub black: usize,
    /// Whether the region reaches past the edge of the picture. Only the part
    /// inside is read.
    pub cut_off: bool,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum RegionError {
    #[error("The region has no size. Drag out a larger one.")]
    NoSize,
    #[error("A polygon needs at least three corners.")]
    TooFewCorners,
    #[error("No pixels are inside the region. Make it larger or move it onto the picture.")]
    Empty,
}

impl Region {
    /// Smallest box around the shape.
    fn bounds(&self) -> Result<(Point, Point), RegionError> {
        let (low, high) = match self {
            Self::Rectangle { a, b } | Self::Ellipse { a, b } if a.is_finite() && b.is_finite() => {
                around(&[*a, *b])
            }
            Self::Rectangle { .. } | Self::Ellipse { .. } => return Err(RegionError::NoSize),
            Self::Circle { centre, radius } => {
                let r = Point::new(*radius, *radius);
                (*centre - r, *centre + r)
            }
            Self::Polygon(corners) if corners.len() < 3 => return Err(RegionError::TooFewCorners),
            Self::Polygon(corners) if !corners.iter().all(|c| c.is_finite()) => {
                return Err(RegionError::NoSize);
            }
            Self::Polygon(corners) => around(corners),
        };
        let sized = high.x > low.x && high.y > low.y;
        let sound = low.is_finite() && high.is_finite();
        (sized && sound)
            .then_some((low, high))
            .ok_or(RegionError::NoSize)
    }

    /// For a point already within the bounds. Of a shape's edges, those on the
    /// left and top are inside, so regions side by side share no pixels.
    fn contains(&self, p: Point) -> bool {
        match self {
            Self::Rectangle { a, b } => {
                (a.x.min(b.x)..a.x.max(b.x)).contains(&p.x)
                    && (a.y.min(b.y)..a.y.max(b.y)).contains(&p.y)
            }
            Self::Circle { centre, radius } => p.distance(*centre) < *radius,
            Self::Ellipse { a, b } => {
                // As a part of the way from the middle to the edge.
                let part = |p: f64, a: f64, b: f64| (2.0 * p - a - b) / (b - a);
                part(p.x, a.x, b.x).hypot(part(p.y, a.y, b.y)) < 1.0
            }
            Self::Polygon(corners) => {
                // A ray to the left crosses the outline an odd number of times.
                let next = corners.iter().cycle().skip(1);
                let crossed = corners.iter().zip(next).filter(|(a, b)| {
                    (a.y <= p.y) != (b.y <= p.y)
                        && a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) <= p.x
                });
                crossed.count() % 2 == 1
            }
        }
    }
}

fn around(points: &[Point]) -> (Point, Point) {
    let first = (points[0], points[0]);
    points.iter().fold(first, |(low, high), p| {
        (
            Point::new(low.x.min(p.x), low.y.min(p.y)),
            Point::new(high.x.max(p.x), high.y.max(p.y)),
        )
    })
}

/// Read a region in one picture. Call it for each frame to follow a brightness
/// over time.
pub fn brightness(
    image: &Yuv,
    encoding: Encoding,
    region: &Region,
) -> Result<Reading, RegionError> {
    let (low, high) = region.bounds()?;
    let (w, h) = (image.width as f64, image.height as f64);
    let columns = low.x.clamp(0.0, w) as usize..high.x.clamp(0.0, w).ceil() as usize;
    let rows = low.y.clamp(0.0, h) as usize..high.y.clamp(0.0, h).ceil() as usize;
    let (mut mean, mut squares) = (Mean::default(), Squares::default());
    let (mut pixels, mut clipped, mut black) = (0, 0, 0);
    for y in rows {
        for x in columns.clone() {
            if region.contains(Point::new(x as f64 + 0.5, y as f64 + 0.5)) {
                let values = stored(image, x, y);
                mean.add(values, 1.0, encoding);
                squares.add(encoding.light(values));
                clipped += usize::from(encoding.is_clipped(values));
                black += usize::from(encoding.is_black(values));
                pixels += 1;
            }
        }
    }
    let (mean, ..) = mean.finish(encoding).ok_or(RegionError::Empty)?;
    Ok(Reading {
        mean,
        spread: squares.spread(mean, pixels),
        pixels,
        clipped,
        black,
        cut_off: low.x < 0.0 || low.y < 0.0 || high.x > w || high.y > h,
    })
}

/// Sums of squares about the middle of the scale, which keeps rounding small.
#[derive(Default)]
struct Squares([f64; 4]);

const MIDDLE: f64 = 128.0;

impl Squares {
    fn add(&mut self, light: Light) {
        for (sum, value) in self.0.iter_mut().zip(parts(light)) {
            *sum += (value - MIDDLE).powi(2);
        }
    }

    fn spread(&self, mean: Light, count: usize) -> Light {
        let n = count as f64;
        let mean = parts(mean);
        let spread = |k: usize| {
            let about_mean = self.0[k] - n * (mean[k] - MIDDLE).powi(2);
            (about_mean.max(0.0) / (n - 1.0).max(1.0)).sqrt()
        };
        Light {
            red: spread(0),
            green: spread(1),
            blue: spread(2),
            overall: spread(3),
        }
    }
}

fn parts(light: Light) -> [f64; 4] {
    [light.red, light.green, light.blue, light.overall]
}
