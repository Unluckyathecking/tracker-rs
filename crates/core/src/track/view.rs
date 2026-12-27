//! What the object looked like at one moment, and how to find that look again.

use super::crop::{Crop, GRID, Region};
use super::kernel::{Candidate, Kernel};
use super::pattern::{NONE, Pattern};
use super::shape::Shape;
use crate::geom::{Cov2, Point};
use crate::image::Yuv;

/// Position, turn and size of the object. Angles run clockwise as seen, since
/// picture y runs down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub centre: Point,
    pub angle: f64,
    pub size: f64,
}

impl Pose {
    pub fn at(centre: Point) -> Self {
        Self {
            centre,
            angle: 0.0,
            size: 1.0,
        }
    }

    /// Where a point fixed to the object lands in the picture.
    pub fn place(&self, offset: Point) -> Point {
        self.centre + offset.rotated(self.angle) * self.size
    }

    /// The uncertainty of a point fixed to the object, as it is in the picture.
    pub fn carry(&self, cov: Cov2) -> Cov2 {
        let (sin, cos) = self.angle.sin_cos();
        cov.through([[cos, -sin], [sin, cos]].map(|row| row.map(|v| v * self.size)))
    }
}

/// Coarsest level: the radius still covers this many pixels.
const COARSE_RADIUS: f64 = 4.0;

/// Finest level used for a large object: more samples than this radius gives
/// cost time and add nothing.
const FINE_RADIUS: f64 = 48.0;

pub struct View {
    /// Pixel-aligned middle of the shape.
    middle: Point,
    shape: Shape,
    levels: Vec<Crop>,
    /// The level that `pattern` was cut from.
    fine: usize,
    pattern: Pattern,
}

/// The view found again in another picture.
#[derive(Clone, Copy, Debug)]
pub struct Match {
    pub pose: Pose,
    /// Correlation of the two looks, 1 for identical up to light and contrast.
    pub score: f64,
    pub cov: Cov2,
}

impl View {
    /// `None` if there is nothing to see: a flat patch cannot be followed.
    pub fn new(image: &Yuv, plane: usize, centre: Point, shape: Shape) -> Option<Self> {
        let region = Region {
            centre,
            half: shape.reach(NONE) + 8.0,
        };
        let step = |level: usize| f64::from(if plane == 0 { 1 } else { 2 } << level);
        let count = (1..)
            .find(|n| shape.coarse() / step(*n) < COARSE_RADIUS || step(*n) > f64::from(GRID))
            .unwrap_or(1);
        let levels = Crop::pyramid(image, plane, region, count);
        let fine = (0..count)
            .find(|n| shape.spread() / step(*n) <= FINE_RADIUS)
            .unwrap_or(count - 1);
        let base = &levels[fine];
        let (x, y) = base.inside(centre);
        let nearest = |v: f32, size: usize| (v.round().max(0.0) as usize).min(size - 1);
        let (i, j) = (nearest(x, base.width), nearest(y, base.height));
        let pattern = Pattern::new(base, (i, j), shape, plane > 0)?;
        Some(Self {
            middle: base.centre_of(i, j),
            shape,
            fine,
            pattern,
            levels,
        })
    }

    pub fn middle(&self) -> Point {
        self.middle
    }

    /// The part of the view that a wrong turn does not move, if that is known. From the middle.
    pub fn pivot(&self) -> Option<Point> {
        self.pattern.pivot()
    }

    pub fn radius(&self) -> f64 {
        self.shape.spread()
    }

    /// [`Shape::apart`] in a picture that shows this view as in `look`.
    pub fn apart(&self, way: Point, look: Pose) -> f64 {
        match self.shape {
            Shape::Disc(_) => way.length(),
            Shape::Block(_) => self.shape.apart(way.rotated(-look.angle)),
        }
    }

    /// How many levels a picture needs to be searched for this view.
    pub fn level_count(&self) -> usize {
        self.levels.len()
    }

    /// Likely places within `reach` of `near`, best first. The turn and size of
    /// `near` say how the object should look compared with this view.
    pub fn search(&self, crops: &[Crop], near: Pose, reach: f64) -> Vec<Candidate> {
        let top = self.levels.len().min(crops.len()) - 1;
        let kernel = Kernel::new(&self.levels[top], self.middle, self.shape, near);
        let one = self.radius() * near.size;
        let mut found = kernel.search(&crops[top], near.centre, reach, |way| {
            self.apart(way, near) <= one
        });
        for level in (0..top).rev() {
            // Refining by least squares can take over once within a pixel or two.
            if crops[level].step < 2 {
                break;
            }
            let kernel = Kernel::new(&self.levels[level], self.middle, self.shape, near);
            let reach = 1.5 * f64::from(crops[level + 1].step);
            for c in &mut found {
                let finer = kernel.search(&crops[level], c.centre, reach, |_| true);
                if let Some(better) = finer.first() {
                    *c = *better;
                }
            }
        }
        found.sort_by(|a, b| b.score.total_cmp(&a.score));
        found
    }

    /// The exact match close to a candidate.
    pub fn refine(&self, crops: &[Crop], from: Pose) -> Option<Match> {
        self.pattern.fit(crops.get(self.fine)?, from)
    }
}

#[cfg(test)]
mod tests {
    use super::super::shape::Block;
    use super::*;

    /// A picture of a ruler. Searching for all of its length in full detail took a quarter of
    /// a second.
    #[test]
    fn a_long_thin_block_is_looked_for_in_coarse_pictures_first() {
        let (width, height) = (400, 400);
        let centre = Point::new(200.0, 200.0);
        let grey = |x: usize, y: usize| match (x.abs_diff(200), y.abs_diff(200)) {
            (0..120, 0..7) => 60,
            _ => 180,
        };
        let mut data: Vec<u8> = (0..height)
            .flat_map(|y| (0..width).map(move |x| grey(x, y)))
            .collect();
        data.resize(Yuv::byte_len(width, height), 128);
        let image = Yuv::new(width, height, data).unwrap();
        let block = Block {
            middle: Point::default(),
            half: Point::new(120.0, 7.0),
            angle: 0.0,
        };
        let view = View::new(&image, 0, centre, Shape::Block(block)).unwrap();
        assert!(view.level_count() >= 3, "{}", view.level_count());
        // And it is still found from there.
        let away = Pose::at(centre + Point::new(9.0, -6.0));
        let crops = Crop::pyramid(
            &image,
            0,
            Region {
                centre,
                half: 180.0,
            },
            view.level_count(),
        );
        let found = view.search(&crops, away, 40.0)[0].centre;
        assert!(found.distance(view.middle()) < 2.0, "{found:?}");
    }
}
