//! Made-up clips of a throw, seen by a camera that is not square-on or whose lens bends the
//! picture. Every pixel is a ray from the camera, so nothing here uses the program's own
//! way to correct either.

use std::path::Path;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::Noise;
use tracker_core::video::{Codec, encode};

pub const G: f64 = 9.81;
pub const FRAMES: usize = 60;
pub const RATE: f64 = 60.0;
/// Metres a second to the right.
pub const ACROSS: f64 = 2.0;
/// The usual size of the board on the wall, in metres. The ball moves in its plane, or in
/// front of it.
pub const BOARD: (f64, f64) = (1.2, 0.8);

const SIZE: (usize, usize) = (640, 480);
const CENTRE: Point = Point::new(320.0, 240.0);
/// Pixels. About what a phone has for a picture of this size.
const FOCAL: f64 = 620.0;
/// From the camera to the middle of the board, in metres.
const AWAY: f64 = 3.0;
const BALL: f64 = 0.06;
/// Each pixel is sampled this many times each way.
const FINE: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lens {
    Straight,
    /// By the formula that the program corrects.
    Bulging(f64),
    /// By another one, in which equal angles are equally far apart in the picture.
    Fisheye,
}

/// Degrees to the right of square-on and above it.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub aside: f64,
    pub above: f64,
    /// How far in front of the board the ball moves, in metres.
    pub before: f64,
    pub lens: Lens,
    /// Width and height, as [`BOARD`].
    pub board: (f64, f64),
}

type Vector = [f64; 3];

fn along(from: Vector, way: Vector, far: f64) -> Vector {
    [0, 1, 2].map(|k| from[k] + far * way[k])
}

fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Metres right of and above the middle of the board, at a time in seconds.
fn place(t: f64) -> Point {
    Point::new(ACROSS * (t - 0.5), 0.5 * G * t * (1.0 - t) - 0.6)
}

impl Camera {
    /// To the right, upwards and backwards, as the camera has them.
    fn axes(&self) -> [Vector; 3] {
        let (s, c) = self.aside.to_radians().sin_cos();
        let (u, d) = self.above.to_radians().sin_cos();
        [[c, 0.0, -s], [-s * u, d, -c * u], [s * d, u, c * d]]
    }

    fn stands(&self) -> Vector {
        self.axes()[2].map(|k| AWAY * k)
    }

    /// Where a place on the wall is in the picture.
    pub fn see(&self, x: f64, y: f64) -> Point {
        self.see_at([x, y, 0.0])
    }

    /// Where the ball is in the picture, at a time in seconds.
    pub fn see_ball(&self, t: f64) -> Point {
        let Point { x, y } = place(t);
        self.see_at([x, y, self.before])
    }

    fn see_at(&self, place: Vector) -> Point {
        let from = along(place, self.stands(), -1.0);
        let [right, up, back] = self.axes().map(|axis| dot(axis, from));
        let flat = Point::new(right, -up) * (FOCAL / -back);
        let far = flat.length();
        let bent = match self.lens {
            _ if far == 0.0 => 0.0,
            Lens::Straight => far,
            // Halving is slow and plain. `far_out` only grows.
            _ => {
                let (mut near, mut wide) = (0.0, far);
                for _ in 0..60 {
                    let half = (near + wide) / 2.0;
                    if self.far_out(half) < far {
                        near = half
                    } else {
                        wide = half
                    }
                }
                near
            }
        };
        CENTRE + flat * (bent / far.max(f64::MIN_POSITIVE))
    }

    /// How far from the middle a straight lens would show what this one shows here.
    fn far_out(&self, far: f64) -> f64 {
        let corner = CENTRE.length();
        match self.lens {
            Lens::Straight => far,
            Lens::Bulging(bulge) => far / (1.0 + bulge * (far / corner).powi(2)),
            Lens::Fisheye => FOCAL * (far / FOCAL).tan(),
        }
    }

    /// The way from the camera that a pixel shows.
    fn ray(&self, at: Point) -> Vector {
        let out = at - CENTRE;
        let far = out.length();
        let out = out * (self.far_out(far) / far.max(1e-9));
        let [right, up, back] = self.axes();
        let way = [0, 1, 2].map(|k| out.x * right[k] - out.y * up[k] - FOCAL * back[k]);
        let length = dot(way, way).sqrt();
        way.map(|k| k / length)
    }

    fn wall(&self, at: Point) -> f64 {
        let (from, way) = (self.stands(), self.ray(at));
        let [x, y, _] = along(from, way, -from[2] / way[2]);
        let (side, top) = (x.abs() - self.board.0 / 2.0, y.abs() - self.board.1 / 2.0);
        let is_frame = side.max(top).abs() < 0.01;
        let grain = 5.0 * ((9.0 * x + 4.0 * y).sin() + (13.0 * y - 5.0 * x).sin());
        // The wall ends above in a straight edge.
        let bare = if y > 0.95 { 60.0 } else { 90.0 };
        if is_frame { 150.0 } else { bare + grain }
    }

    fn hits(&self, at: Point, ball: Vector) -> bool {
        let to = along(ball, self.stands(), -1.0);
        let way = self.ray(at);
        let nearest = dot(to, way);
        dot(to, to) - nearest * nearest < BALL * BALL
    }

    /// Film the throw. `seed` is for the noise of the camera.
    pub fn film(&self, path: &Path, seed: u64) {
        let (w, h) = SIZE;
        let within = |x: usize, y: usize| {
            (0..FINE * FINE).map(move |k| {
                let part = |k: usize| (k as f64 + 0.5) / FINE as f64;
                Point::new(x as f64 + part(k % FINE), y as f64 + part(k / FINE))
            })
        };
        let share = 1.0 / (FINE * FINE) as f64;
        let wall: Vec<f64> = (0..w * h)
            .map(|k| within(k % w, k / w).map(|at| self.wall(at)).sum::<f64>() * share)
            .collect();
        let mut noise = Noise::new(seed);
        let pictures = (0..FRAMES).map(|frame| {
            let t = frame as f64 / RATE;
            let Point { x, y } = place(t);
            let (seen, ball) = (self.see_ball(t), [x, y, self.before]);
            let mut data = vec![128; Yuv::byte_len(w, h)];
            for (k, wall) in wall.iter().enumerate() {
                let (x, y) = (k % w, k / w);
                let is_near = seen.distance(Point::new(x as f64, y as f64)) < 40.0;
                let hit = if is_near {
                    let hits = within(x, y).filter(|at| self.hits(*at, ball));
                    hits.count() as f64 * share
                } else {
                    0.0
                };
                let value = wall + hit * (205.0 - wall) + 2.0 * noise.gaussian();
                data[k] = value.round().clamp(0.0, 255.0) as u8;
            }
            Yuv {
                width: w,
                height: h,
                data,
            }
        });
        encode(path, RATE, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
    }

    /// The corners of the board, from the bottom left one round to the right.
    pub fn corners(&self) -> [Point; 4] {
        let (x, y) = (self.board.0 / 2.0, self.board.1 / 2.0);
        [(-x, -y), (x, -y), (x, y), (-x, y)].map(|(x, y)| self.see(x, y))
    }

    /// Points along the top of the wall.
    pub fn edge(&self) -> Vec<Point> {
        let points = (-3..=3).map(|k| self.see(0.36 * f64::from(k), 0.95));
        points.collect()
    }
}
