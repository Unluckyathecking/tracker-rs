//! Objects that turn or change until they look like nothing that was clicked.

use tracker_core::follow::{Circle, Follower};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::Noise;
use tracker_core::track::Hold;

const WIDTH: usize = 420;
const HEIGHT: usize = 200;
const RADIUS: f64 = 18.0;

/// Radians and radii from one picture to the next.
const TURN: f64 = 0.05;
const SPEED: f64 = 0.25;

/// A pattern on a ball, by the place on its surface in radii.
fn pattern([x, y, z]: [f64; 3], seed: f64) -> f64 {
    let wave = |a: f64, b: f64, c: f64| (a * x + b * y + c * z + 1.7 * seed).sin();
    let sum = wave(2.6, 1.1, 1.9) + wave(-1.3, 2.4, 2.8) + wave(0.7, -2.2, -2.5);
    120.0 + 28.0 * sum
}

struct Rolling {
    seed: u64,
}

impl Rolling {
    fn at(&self, k: usize) -> Point {
        Point::new(60.0 + SPEED * RADIUS * k as f64, 100.0)
    }

    /// The ball rolls out of the plane of the picture, so its far side comes into view.
    fn picture(&self, k: usize) -> Yuv {
        let mut noise = Noise::new(self.seed * 1000 + k as u64);
        let (s, c) = (TURN * k as f64).sin_cos();
        let value = |x: f64, y: f64| {
            let d = (Point::new(x, y) - self.at(k)) * (1.0 / RADIUS);
            let out = d.length();
            if out < 1.0 {
                let z = (1.0 - out * out).sqrt();
                return pattern([c * d.x + s * z, d.y, c * z - s * d.x], self.seed as f64);
            }
            180.0
        };
        let mut data = Vec::with_capacity(Yuv::byte_len(WIDTH, HEIGHT));
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let fine = [0.25, 0.75].map(|j| [0.25, 0.75].map(|i| (x as f64 + i, y as f64 + j)));
                let sum: f64 = fine.iter().flatten().map(|(x, y)| value(*x, *y)).sum();
                data.push(
                    (sum / 4.0 + 1.5 * noise.gaussian())
                        .round()
                        .clamp(0.0, 255.0) as u8,
                );
            }
        }
        data.resize(Yuv::byte_len(WIDTH, HEIGHT), 128);
        Yuv {
            width: WIDTH,
            height: HEIGHT,
            data,
        }
    }

    /// How far off each place is in radii, and the first picture from which all are to be
    /// checked.
    fn follow(&self, pictures: usize) -> (Vec<(usize, f64)>, Option<usize>) {
        let circle = Circle::Drawn {
            centre: self.at(0),
            radius: RADIUS,
        };
        let (mut follower, _) = Follower::start_on(&self.picture(0), 0.0, circle, 0).unwrap();
        let (mut places, mut told) = (vec![], None);
        for k in 1..pictures {
            if let Ok(mark) = follower.step(self.picture(k), k as f64 / 30.0) {
                places.push((k, mark.pixel.distance(self.at(k)) / RADIUS));
                if follower.hold() == Hold::Slid {
                    told = told.or(Some(k));
                }
            }
            if follower.gave_up() {
                break;
            }
        }
        (places, told)
    }
}

/// Before an even wall a ball is followed on, though it shows its other side by the end.
#[test]
fn a_ball_that_rolls_is_followed_and_its_places_are_to_be_checked() {
    for seed in [0, 4] {
        let ball = Rolling { seed };
        let (places, told) = ball.follow(60);
        assert_eq!(places.len(), 59, "{seed}");
        assert!(told.is_some(), "{seed}");
        for (k, off) in places {
            assert!(off < 0.25, "{seed}: {off:.2} radii off in {k}");
        }
    }
}
