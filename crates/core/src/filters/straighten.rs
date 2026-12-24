//! Straightening a tilted view.

use super::warp::{SMALL, Warp};
use super::{BLACK, Clip, Describe, FilterError, Greys, Moves, Step};
use crate::calibration::{Calibration, Lens, Scale};
use crate::geom::Point;
use crate::image::Yuv;
use nalgebra::{Matrix3, Vector3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Redraws the picture as a camera facing the motion squarely would show it, from
/// a rectangle of known shape lying in the plane of motion. The rectangle keeps
/// its middle and its area, and the picture its size, so parts near the edges can
/// fall outside it. What is not in that plane still looks wrong.
///
/// Tracking: moves an object to its corrected place, which is the point of it. The
/// redrawing itself adds up to 0.04 of a pixel for a ball of radius 10 or more, and
/// 0.07 for one of radius 3. Going by its colour, which has half the detail, that
/// is 0.12 and 0.3. The far side of the picture is enlarged, so positions there are
/// less precise. Marking the same rectangle as the scale in the calibration instead
/// moves only the marks, and takes no time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Straighten {
    /// Bottom left, bottom right, top right, top left, in the picture going in.
    pub corners: [Point; 4],
    /// The real size, in any unit. Only the shape matters.
    pub width: f64,
    pub height: f64,
}

struct Straightened {
    clip: Clip,
    back: Matrix3<f64>,
    forward: Matrix3<f64>,
    warp: Warp,
}

impl Describe for Straighten {
    fn example(clip: Clip) -> Self {
        let place = |(x, y)| Point::new(x * clip.width as f64, y * clip.height as f64);
        Self {
            corners: [(0.15, 0.85), (0.8, 0.75), (0.75, 0.2), (0.2, 0.1)].map(place),
            width: 1.2,
            height: 0.8,
        }
    }

    fn table_bytes(&self, clip: Clip) -> f64 {
        Warp::bytes(clip)
    }

    fn prepare(&self, clip: Clip) -> Result<Box<dyn Step>, FilterError> {
        // The same rectangle must do as a scale.
        let scale = Scale::Rectangle {
            corners: self.corners,
            width: self.width,
            height: self.height,
        };
        Calibration {
            scale: Some(scale),
            ..Calibration::pixels(clip.width, clip.height)
        }
        .mapping()?;
        let back = square_to(self.corners) * self.upright();
        let bad = FilterError::from(crate::calibration::CalibrationError::BadRectangle);
        let forward = back.try_inverse().ok_or(bad)?;
        let warp = Warp::new(clip, |p| project(&back, p));
        Ok(Box::new(Straightened {
            clip,
            back,
            forward,
            warp,
        }))
    }
}

impl Straighten {
    /// Takes the upright rectangle in the new picture to a unit square with y up.
    fn upright(&self) -> Matrix3<f64> {
        let [a, b, c, d] = self.corners;
        let (u, v) = (c - a, d - b);
        let area = (u.x * v.y - u.y * v.x).abs() / 2.0;
        let scale = (area / (self.width * self.height)).sqrt();
        let (width, height) = (scale * self.width, scale * self.height);
        let middle = (a + b + c + d) * 0.25;
        Matrix3::new(
            1.0 / width,
            0.0,
            0.5 - middle.x / width,
            0.0,
            -1.0 / height,
            0.5 + middle.y / height,
            0.0,
            0.0,
            1.0,
        )
    }
}

/// The projective map from a unit square to four corners (Heckbert 1989, "Fundamentals
/// of Texture Mapping and Image Warping", section 2.2.3).
fn square_to([a, b, c, d]: [Point; 4]) -> Matrix3<f64> {
    let (p, q, s) = (b - c, d - c, a - b + c - d);
    let cross = |u: Point, v: Point| u.x * v.y - u.y * v.x;
    let (g, h) = (cross(s, q) / cross(p, q), cross(p, s) / cross(p, q));
    let (right, up) = (b - a + b * g, d - a + d * h);
    Matrix3::new(right.x, up.x, a.x, right.y, up.y, a.y, g, h, 1.0)
}

/// `None` on or beyond the horizon.
fn project(map: &Matrix3<f64>, p: Point) -> Option<Point> {
    let v = map * Vector3::new(p.x, p.y, 1.0);
    (v.z > 1e-9).then(|| Point::new(v.x / v.z, v.y / v.z))
}

impl Step for Straightened {
    fn fill(&self, from: &[Arc<Yuv>], plane: usize, top: usize, rows: &mut [u8]) {
        self.warp.fill(&from[0], plane, top, rows);
    }

    /// Places never seen are black.
    fn greys(&self, old: Greys) -> Greys {
        old.with(BLACK)
    }

    fn caution(&self, _: Greys) -> Option<&'static str> {
        Some(SMALL)
    }

    fn moves(&self) -> Option<&dyn Moves> {
        Some(self)
    }
}

impl Moves for Straightened {
    fn forward(&self, p: Point) -> Option<Point> {
        project(&self.forward, p)
    }

    fn back(&self, p: Point) -> Option<Point> {
        project(&self.back, p)
    }

    /// A bulge is round about the middle of the picture, and tilting spoils that.
    fn lens(&self, lens: Lens) -> Option<Lens> {
        (lens.bulge == 0.0).then(|| Lens::perfect(self.clip.width, self.clip.height))
    }
}
