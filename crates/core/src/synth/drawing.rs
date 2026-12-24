//! One picture of a scene, before its noise.

use super::ripples::Ripples;
use super::{Pose, Scene};
use crate::geom::Point;

/// Samples along each side of a pixel.
const SUB: usize = 6;

/// A scene with its ball in one pose. What many pixels share is worked out once.
pub struct Drawing<'a> {
    scene: &'a Scene,
    centre: Point,
    /// Sine and cosine that turn the picture back to the ball's own axes.
    turn: (f64, f64),
    /// At the middle of each pixel, and of each sample.
    ripples: Ripples,
    fine: Ripples,
}

impl<'a> Drawing<'a> {
    pub fn new(scene: &'a Scene, pose: Pose) -> Self {
        let (width, height) = (scene.width, scene.height);
        Self {
            scene,
            centre: pose.centre,
            turn: (-pose.angle).sin_cos(),
            ripples: Ripples::new(width, height, 1),
            fine: Ripples::new(width, height, SUB),
        }
    }

    /// Give the mean colour of each square of side `size`, row by row.
    pub fn each(&self, plane: usize, size: usize, mut give: impl FnMut(f64)) {
        let scene = self.scene;
        let middle = |k: usize| (k * size) as f64 + size as f64 / 2.0;
        let mut sums = vec![0.0; scene.width.div_ceil(size)];
        // Which squares show plain background, in a row that misses the ball and in
        // any other.
        let past_post: Vec<_> = (0..sums.len())
            .map(|i| self.misses_post(middle(i), size))
            .collect();
        let past_both: Vec<_> = (0..sums.len())
            .map(|i| past_post[i] && self.misses_ball(middle(i) - self.centre.x, size))
            .collect();
        for j in 0..scene.height.div_ceil(size) {
            if plane == 0 {
                self.ripples.fill(j, &mut sums);
            }
            let plain = if self.misses_ball(middle(j) - self.centre.y, size) {
                &past_post
            } else {
                &past_both
            };
            for (i, (sum, plain)) in sums.iter().zip(plain).enumerate() {
                give(if *plain {
                    scene.background[plane] + scene.texture * sum / 1.5
                } else {
                    self.square(plane, i, j, size)
                });
            }
        }
    }

    /// Whether a square whose middle is this far to one side of the ball's is well
    /// clear of it.
    fn misses_ball(&self, away: f64, size: usize) -> bool {
        away.abs() >= self.scene.radius + 2.0 * size as f64
    }

    /// Whether a square with its middle at `x` is well clear of the post.
    fn misses_post(&self, x: f64, size: usize) -> bool {
        let reach = 2.0 * size as f64;
        let post = self.scene.post;
        post.is_none_or(|(a, b)| x <= a.min(b) - reach || x >= a.max(b) + reach)
    }

    /// Mean colour over the square in this column and row.
    fn square(&self, plane: usize, column: usize, row: usize, size: usize) -> f64 {
        let (x, y) = ((column * size) as f64, (row * size) as f64);
        let size = size as f64;
        let middle = Point::new(x + size / 2.0, y + size / 2.0);
        let near = within(middle - self.centre, self.scene.radius + 2.0 * size);
        let at_post = self.scene.post.is_some_and(|(a, b)| {
            (middle.x - a).abs() < 2.0 * size || (middle.x - b).abs() < 2.0 * size
        });
        if !near && !at_post {
            return self.colour(plane, middle, || self.ripples.at(column, row));
        }
        let step = size / SUB as f64;
        let mut sum = 0.0;
        for j in 0..SUB {
            for i in 0..SUB {
                let p = Point::new(x + (i as f64 + 0.5) * step, y + (j as f64 + 0.5) * step);
                sum += self.colour(plane, p, || self.fine.at(column * SUB + i, row * SUB + j));
            }
        }
        sum / (SUB * SUB) as f64
    }

    /// Colour at a point, given the ripples there. Only the brightness has them.
    fn colour(&self, plane: usize, p: Point, ripples: impl Fn() -> f64) -> f64 {
        let scene = self.scene;
        let texture = || match plane {
            0 => scene.texture * ripples() / 1.5,
            _ => 0.0,
        };
        if scene.post.is_some_and(|(a, b)| p.x >= a && p.x < b) {
            return if plane == 0 {
                140.0 - 2.0 * texture()
            } else {
                128.0
            };
        }
        let away = p - self.centre;
        let (s, c) = self.turn;
        let local = Point::new(c * away.x - s * away.y, s * away.x + c * away.y);
        if !within(local, scene.radius) {
            return scene.background[plane] + texture();
        }
        let r = scene.radius;
        let spot = local.distance(Point::new(0.45 * r, 0.0)) < 0.28 * r;
        let bar = local.x < -0.2 * r && local.y.abs() < 0.12 * r;
        if spot || bar {
            scene.marking[plane]
        } else {
            scene.ball[plane]
        }
    }
}

/// Whether a length is less than this. Comparing squares saves a slow root, but
/// rounds differently, so it decides only what is not close.
#[inline]
fn within(length: Point, limit: f64) -> bool {
    let (square, most) = (length.x * length.x + length.y * length.y, limit * limit);
    if (square - most).abs() > 1e-9 * most {
        square < most
    } else {
        length.length() < limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_on_the_edge_is_inside_only_if_its_length_says_so() {
        let mut squares_differ = 0;
        for limit in [10.0, 12.0, 14.0, 31.5] {
            for k in 0..1000 {
                let p = Point::new(limit, 0.0).rotated(f64::from(k) / 100.0);
                assert_eq!(within(p, limit), p.length() < limit, "{p:?}");
                let square = p.x * p.x + p.y * p.y;
                squares_differ += u32::from((square < limit * limit) != (p.length() < limit));
            }
        }
        assert!(
            squares_differ > 0,
            "these points do not test the close cases"
        );
    }
}
