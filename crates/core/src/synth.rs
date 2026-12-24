//! Rendered scenes whose true motion is known.
//!
//! Shapes are drawn by sampling their geometry several times inside each pixel.
//! Nothing here uses the tracker's own interpolation, so a tracker cannot look
//! good by sharing its mistakes with the test picture.

use crate::geom::Point;
use crate::image::Yuv;

/// Small repeatable random source (SplitMix64, Steele and others 2014).
#[derive(Clone, Debug)]
pub struct Noise(u64);

impl Noise {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Even over `[0, 1)`.
    pub fn uniform(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Mean 0, standard deviation 1 (Box and Muller 1958).
    pub fn gaussian(&mut self) -> f64 {
        let r = (-2.0 * (1.0 - self.uniform()).ln()).sqrt();
        r * (std::f64::consts::TAU * self.uniform()).cos()
    }
}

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

/// Samples along each side of a pixel.
const SUB: usize = 6;

/// Ripples that make up the background: how fast each climbs along x and y, and
/// where it starts.
const RIPPLES: [(f64, f64, f64); 3] = [(0.11, 0.05, 0.3), (-0.04, 0.13, 1.1), (0.29, -0.21, 2.0)];

/// Sines and cosines of the ripples along each edge of a picture. Those at every
/// pixel follow from `sin(a + b)`, which saves working out a sine for each.
struct Ripples {
    across: Vec<[(f64, f64); 3]>,
    down: Vec<[(f64, f64); 3]>,
}

impl Ripples {
    fn new(width: usize, height: usize) -> Self {
        let middle = |k: usize| k as f64 + 0.5;
        Self {
            across: (0..width)
                .map(|i| RIPPLES.map(|(fx, _, start)| (fx * middle(i) + start).sin_cos()))
                .collect(),
            down: (0..height)
                .map(|j| RIPPLES.map(|(_, fy, _)| (fy * middle(j)).sin_cos()))
                .collect(),
        }
    }

    /// Their sum at the middle of a pixel.
    fn at(&self, i: usize, j: usize) -> f64 {
        let pairs = self.across[i].iter().zip(&self.down[j]);
        pairs.map(|(a, b)| a.0 * b.1 + a.1 * b.0).sum()
    }
}

impl Scene {
    pub fn render(&self, pose: Pose, seed: u64) -> Yuv {
        let (w, h) = (self.width, self.height);
        let mut noise = Noise::new(seed);
        let ripples = Ripples::new(w, h);
        let mut data = Vec::with_capacity(Yuv::byte_len(w, h));
        for (plane, size) in [(0, 1), (1, 2), (2, 2)] {
            for j in 0..h.div_ceil(size) {
                for i in 0..w.div_ceil(size) {
                    let (x, y) = ((i * size) as f64, (j * size) as f64);
                    let value = if !self.is_open(pose, x, y, size) {
                        self.pixel(pose, plane, x, y, size)
                    } else if plane == 0 {
                        self.background[0] + self.texture * ripples.at(i, j) / 1.5
                    } else {
                        self.background[plane]
                    };
                    let grain = if self.noise > 0.0 {
                        self.noise * noise.gaussian()
                    } else {
                        0.0
                    };
                    data.push((value + grain).round().clamp(0.0, 255.0) as u8);
                }
            }
        }
        Yuv {
            width: w,
            height: h,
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
        let mut noise = Noise::new(seed);
        let data = sums
            .iter()
            .map(|sum| {
                let mean = f64::from(*sum) / poses.len() as f64;
                (mean + self.noise * noise.gaussian()).round() as u8
            })
            .collect();
        Yuv {
            width: self.width,
            height: self.height,
            data,
        }
    }

    /// Whether this square is well clear of the ball and the post.
    fn is_open(&self, pose: Pose, x: f64, y: f64, size: usize) -> bool {
        let size = size as f64;
        let middle = Point::new(x + size / 2.0, y + size / 2.0);
        let away = middle - pose.centre;
        let reach = self.radius + 2.0 * size;
        (away.x.abs() >= reach || away.y.abs() >= reach)
            && self.post.is_none_or(|(a, b)| {
                middle.x <= a.min(b) - 2.0 * size || middle.x >= a.max(b) + 2.0 * size
            })
    }

    /// Mean colour over a square of side `size` with its corner at `(x, y)`.
    fn pixel(&self, pose: Pose, plane: usize, x: f64, y: f64, size: usize) -> f64 {
        let size = size as f64;
        let middle = Point::new(x + size / 2.0, y + size / 2.0);
        let near = middle.distance(pose.centre) < self.radius + 2.0 * size;
        let at_post = self.post.is_some_and(|(a, b)| {
            (middle.x - a).abs() < 2.0 * size || (middle.x - b).abs() < 2.0 * size
        });
        if !near && !at_post {
            return self.colour(pose, plane, middle);
        }
        let step = size / SUB as f64;
        let mut sum = 0.0;
        for j in 0..SUB {
            for i in 0..SUB {
                let p = Point::new(x + (i as f64 + 0.5) * step, y + (j as f64 + 0.5) * step);
                sum += self.colour(pose, plane, p);
            }
        }
        sum / (SUB * SUB) as f64
    }

    fn colour(&self, pose: Pose, plane: usize, p: Point) -> f64 {
        let texture = if plane == 0 {
            let ripple = |(fx, fy, start): (f64, f64, f64)| (fx * p.x + fy * p.y + start).sin();
            self.texture * RIPPLES.map(ripple).iter().sum::<f64>() / 1.5
        } else {
            0.0
        };
        if self.post.is_some_and(|(a, b)| p.x >= a && p.x < b) {
            return if plane == 0 {
                140.0 - 2.0 * texture
            } else {
                128.0
            };
        }
        let local = (p - pose.centre).rotated(-pose.angle);
        if local.length() >= self.radius {
            return self.background[plane] + texture;
        }
        let r = self.radius;
        let spot = local.distance(Point::new(0.45 * r, 0.0)) < 0.28 * r;
        let bar = local.x < -0.2 * r && local.y.abs() < 0.12 * r;
        if spot || bar {
            self.marking[plane]
        } else {
            self.ball[plane]
        }
    }
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn open_background_is_drawn_as_the_slow_way_would() {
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
                let image = scene.render(pose, 0);
                for (plane, size) in [(0, 1), (1, 2), (2, 2)] {
                    let (seen, w, _) = image.plane(plane);
                    for (n, value) in seen.iter().enumerate() {
                        let (x, y) = ((n % w * size) as f64, (n / w * size) as f64);
                        let slow = scene.pixel(pose, plane, x, y, size);
                        assert_eq!(*value, slow.round().clamp(0.0, 255.0) as u8);
                    }
                }
            }
        }
    }

    #[test]
    fn noise_has_the_stated_spread_and_repeats() {
        let mut rng = Noise::new(9);
        let draws: Vec<f64> = (0..20_000).map(|_| rng.gaussian()).collect();
        let mean = draws.iter().sum::<f64>() / 20_000.0;
        let var = draws.iter().map(|d| (d - mean).powi(2)).sum::<f64>() / 20_000.0;
        assert!(mean.abs() < 0.03 && (var - 1.0).abs() < 0.04);
        assert_eq!(Noise::new(4).next(), Noise::new(4).next());
    }
}
