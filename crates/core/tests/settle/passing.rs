//! Lab: a ball that passes the edge of something, across it or along it.

use std::f64::consts::{FRAC_PI_2, TAU};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::Noise;

const WIDTH: usize = 400;
const HEIGHT: usize = 300;
const PICTURES: usize = 24;
const RATE: f64 = 30.0;
const EACH: u64 = 50;
const BEHIND: [&str; 4] = ["line", "half", "disc", "board"];

struct Passing {
    behind: &'static str,
    radius: f64,
    /// Where the edge is nearest to the path, and the direction across it.
    edge: Point,
    out: Point,
    /// Half the size of the disc or board, or of the thickness of the line.
    large: f64,
    /// The path's middle and direction, in one picture.
    middle: Point,
    step: Point,
    turn: f64,
    spin: f64,
    ball: f64,
    marking: f64,
    /// Brightness on the near side of the edge, and beyond it.
    walls: (f64, f64),
    grain: f64,
}

/// Follows every fourth clip as a student would. A clip is named after what is in it.
pub fn clips(part: u64) {
    let mut group = 0;
    for behind in BEHIND {
        for marked in [false, true] {
            for small in [false, true] {
                for seed in (0..EACH).filter(|n| n % 4 == part) {
                    let from = 200_000 + 1_000 * group + seed;
                    follow(behind, marked, small, seed, from);
                }
                group += 1;
            }
        }
    }
}

fn follow(behind: &'static str, marked: bool, small: bool, seed: u64, from: u64) {
    let mut rng = Noise::new(from);
    let clip = Passing::new(behind, marked, small, seed.is_multiple_of(2), &mut rng);
    let pictures: Vec<Yuv> = (0..PICTURES)
        .map(|k| clip.picture(k, 1_000 * from + k as u64))
        .collect();
    let truths: Vec<Point> = (0..PICTURES).map(|k| clip.at(k)).collect();
    let misses: Vec<Point> = truths
        .iter()
        .map(|_| Point::new(rng.uniform() - 0.5, rng.uniform() - 0.5) * (0.1 * clip.radius))
        .collect();
    let look = if marked { "marked" } else { "plain" };
    let size = if small { "small" } else { "larger" };
    let head = format!("pass, {behind}, {look}, {size}|{seed}");
    let still = [0.0; PICTURES];
    crate::student(
        &head,
        &pictures,
        &truths,
        &misses,
        &still,
        clip.radius,
        RATE,
        None,
    );
}

impl Passing {
    fn new(behind: &'static str, marked: bool, small: bool, across: bool, rng: &mut Noise) -> Self {
        let mut within = |a: f64, b: f64| a + (b - a) * rng.uniform();
        let radius = if small {
            within(4.5, 8.0)
        } else {
            within(14.0, 24.0)
        };
        let angle = within(0.0, TAU);
        // A board stands straight, so its sides are met straight on.
        let angle = if behind == "board" {
            (angle / FRAC_PI_2).floor() * FRAC_PI_2
        } else {
            angle
        };
        let out = Point::new(1.0, 0.0).rotated(angle);
        let edge = Point::new(within(190.0, 210.0), within(140.0, 160.0));
        let large = match behind {
            "line" => within(2.0, 5.0),
            _ => within(1.8, 3.5) * radius,
        };
        let gap = within(0.05, 0.4);
        let step = 6.0 * radius / (PICTURES - 1) as f64;
        let (middle, step) = if across {
            (edge, out * step)
        } else {
            (
                edge - out * ((1.0 + gap) * radius),
                Point::new(-out.y, out.x) * step,
            )
        };
        let side = if within(0.0, 1.0) < 0.5 { -1.0 } else { 1.0 };
        let ball = if side < 0.0 {
            within(155.0, 205.0)
        } else {
            within(50.0, 100.0)
        };
        let next = ball + side * within(45.0, 80.0);
        let other = next + side * within(20.0, 60.0);
        let walls = if within(0.0, 1.0) < 0.5 {
            (next, other)
        } else {
            (other, next)
        };
        let mark = ball - side * within(30.0, 60.0);
        Self {
            behind,
            radius,
            edge,
            out,
            large,
            middle,
            step,
            turn: within(0.0, TAU),
            spin: within(-0.15, 0.15),
            ball,
            marking: if marked { mark } else { ball },
            walls,
            grain: within(1.0, 3.0),
        }
    }

    fn at(&self, k: usize) -> Point {
        self.middle + self.step * (k as f64 - 0.5 * (PICTURES - 1) as f64)
    }

    /// How far a place is past the edge. Less than nothing on the near side.
    fn past(&self, p: Point) -> f64 {
        let q = p - self.edge;
        let along = q.x * self.out.x + q.y * self.out.y;
        let r = q - self.out * self.large;
        match self.behind {
            "line" => self.large - (along - self.large).abs(),
            "half" => along,
            "disc" => self.large - r.length(),
            "board" => self.large - r.x.abs().max(r.y.abs()),
            _ => unreachable!(),
        }
    }

    fn picture(&self, k: usize, seed: u64) -> Yuv {
        let mut noise = Noise::new(seed);
        let centre = self.at(k);
        let turn = self.turn + self.spin * k as f64;
        let share = |past: f64| (0.5 + past / 2.0).clamp(0.0, 1.0);
        let mix = |a: f64, b: f64, share: f64| a + (b - a) * share;
        let mut data = Vec::with_capacity(Yuv::byte_len(WIDTH, HEIGHT));
        for j in 0..HEIGHT {
            for i in 0..WIDTH {
                let p = Point::new(i as f64 + 0.5, j as f64 + 0.5);
                let wall = mix(self.walls.0, self.walls.1, share(self.past(p)));
                let own = (p - centre).rotated(-turn);
                let spot = own.distance(Point::new(0.45 * self.radius, 0.0));
                let on_ball = mix(self.ball, self.marking, share(0.28 * self.radius - spot));
                let grey = mix(wall, on_ball, share(self.radius - own.length()));
                data.push(
                    (grey + self.grain * noise.gaussian())
                        .round()
                        .clamp(0.0, 255.0) as u8,
                );
            }
        }
        data.resize(Yuv::byte_len(WIDTH, HEIGHT), 128);
        Yuv::new(WIDTH, HEIGHT, data).unwrap()
    }
}
