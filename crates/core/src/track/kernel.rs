//! Finding likely places by normalised cross-correlation.

use super::crop::Crop;
use super::pattern::{NONE, weight};
use super::shape::Shape;
use super::view::Pose;
use crate::geom::Point;

/// A place worth refining.
#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pub centre: Point,
    pub score: f64,
}

/// The disc at one level, ready for normalised cross-correlation.
pub struct Kernel {
    half: usize,
    side: usize,
    /// Weight times value, with weighted mean zero and unit energy.
    shape: Vec<f32>,
    weights: Vec<f32>,
}

impl Kernel {
    pub fn new(level: &Crop, middle: Point, shape: Shape, look: Pose) -> Self {
        let step = f64::from(level.step);
        let half = (shape.reach(NONE) * look.size / step).ceil().max(1.0) as usize;
        let side = 2 * half + 1;
        let back = Pose {
            centre: middle,
            angle: -look.angle,
            size: 1.0 / look.size,
        };
        let mut weights = Vec::with_capacity(side * side);
        let mut values = Vec::with_capacity(side * side);
        for j in 0..side {
            for i in 0..side {
                let offset = Point::new(i as f64 - half as f64, j as f64 - half as f64) * step;
                weights.push(weight(shape.share(offset, look)) as f32);
                let (x, y) = level.inside(back.place(offset));
                values.push(level.cubic(x, y));
            }
        }
        // In double precision, because the shape has to add up to zero. What is left over
        // is multiplied by the brightness, and makes an even wall look like a faint object.
        let pairs = || {
            weights
                .iter()
                .zip(&values)
                .map(|(w, v)| (f64::from(*w), f64::from(*v)))
        };
        let total: f64 = pairs().map(|(w, _)| w).sum();
        let mean = pairs().map(|(w, v)| w * v).sum::<f64>() / total;
        let energy: f64 = pairs().map(|(w, v)| w * (v - mean).powi(2)).sum();
        let scale = 1.0 / energy.max(1e-6).sqrt();
        Self {
            half,
            side,
            shape: pairs()
                .map(|(w, v)| (w * (v - mean) * scale) as f32)
                .collect(),
            weights: pairs().map(|(w, _)| (w / total.sqrt()) as f32).collect(),
        }
    }

    /// Best places for the shape within `reach` of `near`, none of them `same` as another by
    /// the way from one to the other. A far match must be a little better than a near one.
    pub fn search(
        &self,
        crop: &Crop,
        near: Point,
        reach: f64,
        same: impl Fn(Point) -> bool,
    ) -> Vec<Candidate> {
        const MOST: usize = 3;
        const FAR_COST: f32 = 0.1;
        let step = f64::from(crop.step);
        let (x, y) = crop.inside(near);
        let span = (reach / step) as f32;
        let range = |c: f32, size: usize| {
            let low = (c - span).round().max(self.half as f32) as usize;
            let high = (c + span).round().min(size as f32 - self.half as f32 - 1.0);
            low..(high.max(-1.0) + 1.0) as usize
        };
        let (columns, rows) = (range(x, crop.width), range(y, crop.height));
        if columns.is_empty() || rows.is_empty() {
            return Vec::new();
        }
        let across = columns.len();
        let mut scores = self.correlate(crop, &columns, &rows);
        let place = |k: usize| crop.centre_of(columns.start + k % across, rows.start + k / across);
        for (k, s) in scores.iter_mut().enumerate() {
            let far = place(k).distance(near) / reach.max(1.0);
            *s -= FAR_COST * (far.min(1.0) as f32).powi(2);
        }
        let mut found = Vec::new();
        while found.len() < MOST {
            let Some((k, score)) = scores
                .iter()
                .copied()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .filter(|(_, s)| *s > 0.0)
            else {
                break;
            };
            let centre = place(k);
            found.push(Candidate {
                centre,
                score: f64::from(score),
            });
            for (k, s) in scores.iter_mut().enumerate() {
                if same(place(k) - centre) {
                    *s = f32::NEG_INFINITY;
                }
            }
        }
        found
    }

    /// Weighted normalised cross-correlation at every place in the ranges.
    fn correlate(
        &self,
        crop: &Crop,
        columns: &std::ops::Range<usize>,
        rows: &std::ops::Range<usize>,
    ) -> Vec<f32> {
        /// A place that varies by less than a hundredth of a grey level is blank.
        const BLANK: f64 = 0.01 * 0.01;
        let across = columns.len();
        let norm: f64 = self.weights.iter().map(|w| f64::from(*w)).sum();
        let mut scores = Vec::with_capacity(across * rows.len());
        // On a smooth wall each result is a small difference of large sums. In single
        // precision only rounding is left of it, and can make the wall look better than
        // the object.
        let (mut both, mut first, mut second) = (
            vec![0.0f64; across],
            vec![0.0f64; across],
            vec![0.0f64; across],
        );
        for row in rows.clone() {
            both.fill(0.0);
            first.fill(0.0);
            second.fill(0.0);
            for j in 0..self.side {
                let line = &crop.data[(row + j - self.half) * crop.width..][..crop.width];
                for i in 0..self.side {
                    let (k, w) = (
                        self.shape[j * self.side + i],
                        self.weights[j * self.side + i],
                    );
                    if w == 0.0 {
                        continue;
                    }
                    let start = columns.start + i - self.half;
                    let pixels = &line[start..start + across];
                    for (((b, f), s), p) in
                        both.iter_mut().zip(&mut first).zip(&mut second).zip(pixels)
                    {
                        let (k, w, p) = (f64::from(k), f64::from(w), f64::from(*p));
                        *b += k * p;
                        *f += w * p;
                        *s += w * p * p;
                    }
                }
            }
            // `weights` sum to `norm`, whose square is the plain total weight.
            scores.extend(both.iter().zip(&first).zip(&second).map(|((b, f), s)| {
                let energy = (s - f * f / norm) * norm;
                if energy > BLANK * norm * norm {
                    (b / energy.sqrt()) as f32
                } else {
                    0.0
                }
            }));
        }
        scores
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::Noise;

    fn coarse(brightness: impl FnMut((usize, usize)) -> f64) -> Crop {
        const SIDE: usize = 48;
        let places = (0..SIDE).flat_map(|j| (0..SIDE).map(move |i| (i, j)));
        Crop {
            left: 0,
            top: 0,
            width: SIDE,
            height: SIDE,
            step: 16,
            data: places.map(brightness).map(|v| v as f32).collect(),
        }
    }

    #[test]
    fn no_wall_is_more_like_the_object_than_the_object_itself() {
        let middle = Point::new(392.0, 392.0);
        let radius = 116.0;
        let mut noise = Noise::new(1);
        for wall in 120..240 {
            let wall = f64::from(wall);
            let ball = coarse(|(i, j)| match (i as f64 - 24.0, j as f64 - 24.0) {
                (x, y) if x.hypot(y) < 6.5 => 105.0 - 5.0 * x,
                _ => wall,
            });
            // Lit softly: two grey levels darker in the middle than at the sides.
            let plain = coarse(|(i, j)| {
                let out = (i as f64 - 24.0).hypot(j as f64 - 24.0) / 24.0;
                wall + 2.0 * out * out + 0.03 * noise.gaussian()
            });
            let kernel = Kernel::new(&ball, middle, Shape::Disc(radius), Pose::at(middle));
            let best = |crop| kernel.search(crop, middle, 200.0, |p| p.length() <= radius)[0].score;
            assert!((best(&ball) - 1.0).abs() < 1e-3, "ball {}", best(&ball));
            assert!(best(&plain) < 0.9, "wall {wall}: {}", best(&plain));
        }
    }

    /// The most that a wall, even but for `noise` grey levels, is like an object.
    /// `object` gives the brightness at a place in radii from the centre.
    fn even_wall(
        object: impl Fn(f64, f64) -> f64,
        (radius, step): (f64, i32),
        wall: f64,
        noise: impl FnMut() -> f64,
    ) -> f64 {
        const ROOM: usize = 4;
        let samples = radius / f64::from(step);
        let middle = (NONE * samples).ceil() as usize + ROOM;
        let side = 2 * middle + 1;
        let crop = |data: Vec<f64>| Crop {
            left: 0,
            top: 0,
            width: side,
            height: side,
            step,
            data: data.into_iter().map(|v| v as f32).collect(),
        };
        let out = |k: usize| (k as f64 - middle as f64) / samples;
        let looks = (0..side * side).map(|k| object(out(k % side), out(k / side)));
        let even = std::iter::repeat_with(noise).map(|n| wall + n);
        let centre = Point::new(1.0, 1.0) * ((middle as f64 + 0.5) * f64::from(step));
        let kernel = Kernel::new(
            &crop(looks.collect()),
            centre,
            Shape::Disc(radius),
            Pose::at(centre),
        );
        let reach = f64::from(step) * ROOM as f64;
        let found = kernel.search(
            &crop(even.take(side * side).collect()),
            centre,
            reach,
            |p| p.length() <= radius,
        );
        found.first().map_or(0.0, |c| c.score)
    }

    /// The most over many sizes and three walls, for an object that darkens by
    /// `contrast` grey levels in one radius.
    fn even_walls_against(contrast: f64) -> f64 {
        let mut noise = Noise::new(1);
        let mut most = 0.0f64;
        for radius in (66..=200).map(f64::from) {
            for wall in [60.0, 150.0, 250.0] {
                let object = |_: f64, y: f64| 200.0 - contrast * y;
                let like = even_wall(object, (radius, 16), wall, || 0.012 * noise.gaussian());
                most = most.max(like);
            }
        }
        most
    }

    #[test]
    fn no_even_wall_is_like_a_very_faint_object() {
        let most = even_walls_against(3.0);
        assert!(most < 0.75, "{most}");
    }

    #[test]
    fn no_even_wall_is_like_a_faint_object() {
        let most = even_walls_against(10.0);
        assert!(most < 0.75, "{most}");
    }

    /// The most over many bright walls, for a large ball five grey levels darker.
    fn bright_walls_against_a_ball(step: i32, noise: f64) -> f64 {
        let mut random = Noise::new(1);
        let mut most = 0.0f64;
        for wall in (200..=250).step_by(5).map(f64::from) {
            let ball = |x: f64, y: f64| if x.hypot(y) < 1.0 { wall - 5.0 } else { wall };
            let like = even_wall(ball, (200.0, step), wall, || noise * random.gaussian());
            most = most.max(like);
        }
        most
    }

    #[test]
    fn no_bright_wall_is_like_a_large_faint_ball() {
        let most = bright_walls_against_a_ball(4, 0.012);
        assert!(most < 0.75, "{most}");
    }

    #[test]
    fn no_blank_wall_is_like_a_large_ball_in_fine_detail() {
        let most = bright_walls_against_a_ball(2, 0.0002);
        assert!(most < 0.75, "{most}");
    }

    #[test]
    fn a_wall_that_is_only_just_not_blank_is_nothing_like_a_large_ball() {
        let most = bright_walls_against_a_ball(2, 0.012);
        assert!(most < 0.2, "{most}");
    }
}
