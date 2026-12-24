//! Rendered scenes whose true motion is known.
//!
//! Shapes are drawn by sampling their geometry several times inside each pixel.
//! Nothing here uses the tracker's own interpolation, so a tracker cannot look
//! good by sharing its mistakes with the test picture.

mod drawing;
mod noise;
mod ripples;

pub use noise::Noise;

use crate::geom::Point;
use crate::image::Yuv;
use drawing::Drawing;
use noise::Grain;

/// Brightness and the two colour values, 0 to 255.
pub type Colour = [f64; 3];

/// Where the ball is and how it is turned, in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub centre: Point,
    pub angle: f64,
}

/// A marked ball over a textured background.
#[derive(Clone, Debug)]
pub struct Scene {
    pub width: usize,
    pub height: usize,
    pub radius: f64,
    pub ball: Colour,
    pub marking: Colour,
    pub background: Colour,
    /// Strength of the background pattern in grey levels.
    pub texture: f64,
    /// Camera noise in grey levels.
    pub noise: f64,
    /// A post in front of the ball, from one x to another.
    pub post: Option<(f64, f64)>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            width: 640,
            height: 480,
            radius: 14.0,
            ball: [200.0, 128.0, 128.0],
            marking: [60.0, 128.0, 128.0],
            background: [90.0, 128.0, 128.0],
            texture: 12.0,
            noise: 0.0,
            post: None,
        }
    }
}

impl Scene {
    pub fn render(&self, pose: Pose, seed: u64) -> Yuv {
        let mut grain = Grain::new(seed, self.noise);
        let drawing = Drawing::new(self, pose);
        let mut data = Vec::with_capacity(Yuv::byte_len(self.width, self.height));
        for (plane, size) in [(0, 1), (1, 2), (2, 2)] {
            drawing.each(plane, size, |value| data.push(grain.add(value)));
        }
        Yuv {
            width: self.width,
            height: self.height,
            data,
        }
    }

    /// What a camera records when its shutter stays open while the ball passes
    /// through all these poses.
    pub fn render_blurred(&self, poses: &[Pose], seed: u64) -> Yuv {
        let still = Self {
            noise: 0.0,
            ..self.clone()
        };
        let mut sums = vec![0u32; Yuv::byte_len(self.width, self.height)];
        for pose in poses {
            for (sum, v) in sums.iter_mut().zip(still.render(*pose, 0).data) {
                *sum += u32::from(v);
            }
        }
        let mut grain = Grain::new(seed, self.noise);
        let data = sums
            .iter()
            .map(|sum| grain.add(f64::from(*sum) / poses.len() as f64))
            .collect();
        Yuv {
            width: self.width,
            height: self.height,
            data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ripples::RIPPLES;
    use super::*;

    #[test]
    fn a_plain_ball_balances_at_its_true_centre() {
        let scene = Scene {
            marking: [200.0, 128.0, 128.0],
            texture: 0.0,
            ..Scene::default()
        };
        let centre = Point::new(300.27, 211.64);
        let image = scene.render(Pose { centre, angle: 0.4 }, 0);
        let (luma, w, _) = image.plane(0);
        let (mut sum, mut mean) = (0.0, Point::default());
        for (k, v) in luma.iter().enumerate() {
            let excess = f64::from(*v) - 90.0;
            // Pixel k covers a unit square, so its middle is half a pixel in.
            mean = mean + Point::new((k % w) as f64 + 0.5, (k / w) as f64 + 0.5) * excess;
            sum += excess;
        }
        assert!((mean * (1.0 / sum)).distance(centre) < 0.01);
        let area = std::f64::consts::PI * 14.0 * 14.0;
        assert!((sum / 110.0 / area - 1.0).abs() < 0.01);
    }

    /// Mean colour of a pixel of side `size`, straight from the shapes.
    fn slow(scene: &Scene, pose: Pose, plane: usize, corner: Point, size: f64) -> f64 {
        let colour = |p: Point| {
            let ripple = |(fx, fy, start): (f64, f64, f64)| (fx * p.x + fy * p.y + start).sin();
            let texture = if plane == 0 {
                scene.texture * RIPPLES.map(ripple).iter().sum::<f64>() / 1.5
            } else {
                0.0
            };
            let local = (p - pose.centre).rotated(-pose.angle);
            let r = scene.radius;
            let spot = local.distance(Point::new(0.45 * r, 0.0)) < 0.28 * r;
            let bar = local.x < -0.2 * r && local.y.abs() < 0.12 * r;
            if scene.post.is_some_and(|(a, b)| p.x >= a && p.x < b) {
                [140.0 - 2.0 * texture, 128.0, 128.0][plane]
            } else if local.length() >= r {
                scene.background[plane] + texture
            } else if spot || bar {
                scene.marking[plane]
            } else {
                scene.ball[plane]
            }
        };
        let middle = corner + Point::new(size / 2.0, size / 2.0);
        let beside = |x: f64| (middle.x - x).abs() < 2.0 * size;
        let near = middle.distance(pose.centre) < scene.radius + 2.0 * size;
        if !near && !scene.post.is_some_and(|(a, b)| beside(a) || beside(b)) {
            return colour(middle);
        }
        let step = |k: usize| (k as f64 + 0.5) * size / 6.0;
        let samples = (0..36).map(|k| colour(corner + Point::new(step(k % 6), step(k / 6))));
        samples.sum::<f64>() / 36.0
    }

    /// Every value of a picture in the order it is stored, before noise and rounding.
    fn slow_picture(scene: &Scene, pose: Pose) -> Vec<f64> {
        let mut values = Vec::new();
        for (plane, size) in [(0, 1), (1, 2), (2, 2)] {
            for j in 0..scene.height.div_ceil(size) {
                for i in 0..scene.width.div_ceil(size) {
                    let corner = Point::new((i * size) as f64, (j * size) as f64);
                    values.push(slow(scene, pose, plane, corner, size as f64));
                }
            }
        }
        values
    }

    fn stored(value: f64) -> u8 {
        value.round().clamp(0.0, 255.0) as u8
    }

    #[test]
    fn a_picture_is_drawn_as_the_slow_way_would() {
        let sides = [(641, 479), (64, 48), (1, 1)];
        let posts = [None, Some((20.4, 41.7)), Some((-5.0, 3.0))];
        for (k, (width, height)) in sides.into_iter().enumerate() {
            for post in posts {
                let scene = Scene {
                    width,
                    height,
                    post,
                    ..Scene::default()
                };
                let centre = Point::new(30.25 + 9.0 * k as f64, 22.75);
                let pose = Pose { centre, angle: 0.4 };
                let slow: Vec<u8> = slow_picture(&scene, pose).into_iter().map(stored).collect();
                assert!(scene.render(pose, 0).data == slow, "{width} {post:?}");
            }
        }
    }

    #[test]
    fn noise_and_blur_are_added_as_the_slow_way_would() {
        let scene = Scene {
            width: 65,
            height: 47,
            ball: [200.0, 90.0, 170.0],
            marking: [60.0, 150.0, 110.0],
            background: [90.0, 120.0, 140.0],
            noise: 3.0,
            post: Some((40.4, 48.7)),
            ..Scene::default()
        };
        let poses = [0.0, 1.0, 2.0].map(|k| Pose {
            centre: Point::new(30.25 + 2.5 * k, 22.75 - k),
            angle: 0.4 + 0.1 * k,
        });
        let noisy = |values: Vec<f64>| -> Vec<u8> {
            let mut noise = Noise::new(7);
            let add = |value| stored(value + scene.noise * noise.gaussian());
            values.into_iter().map(add).collect()
        };
        let still = noisy(slow_picture(&scene, poses[0]));
        assert!(scene.render(poses[0], 7).data == still, "still");

        // The camera adds up pictures that are already whole numbers.
        let seen = poses.map(|pose| slow_picture(&scene, pose));
        let mean = |k: usize| seen.iter().map(|p| f64::from(stored(p[k]))).sum::<f64>() / 3.0;
        let blurred = noisy((0..seen[0].len()).map(mean).collect());
        assert!(scene.render_blurred(&poses, 7).data == blurred, "blurred");
    }
}
