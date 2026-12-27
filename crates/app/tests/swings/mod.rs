//! Clips of the school practicals, beside a rule of a known length.

use std::path::{Path, PathBuf};
use tracker_core::geom::Point;
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, encode};

pub const G: f64 = 9.81;

/// Pixels to a metre, and the ends of the rule of 1 m.
const SCALE: f64 = 380.0;
pub const RULE: (Point, Point) = (Point::new(30.0, 430.0), Point::new(30.0, 50.0));

/// Metres from the hook to the middle of the bob.
pub const LENGTH: f64 = 0.7;

/// Kilograms on the spring, and newtons for each metre.
pub const MASS: f64 = 0.2;
pub const STIFFNESS: f64 = 25.0;

fn film(path: &Path, rate: f64, frames: usize, place: impl Fn(f64) -> Point) {
    let scene = Scene {
        noise: 2.0,
        ..Scene::default()
    };
    let pictures = (0..frames).map(|frame| {
        let centre = place(frame as f64 / rate);
        let mut picture = scene.render(Pose { centre, angle: 0.0 }, frame as u64);
        for row in picture.data.chunks_mut(scene.width).take(430).skip(50) {
            row[18..30].fill(230);
        }
        picture
    });
    encode(path, rate, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
}

/// Let go at this many degrees, worked out in small steps with the whole sine. It dies away as
/// real ones do.
fn angles(degrees: f64) -> impl Fn(f64) -> f64 {
    const STEP: f64 = 1.0 / 3840.0;
    let (mut angle, mut speed) = (degrees.to_radians(), 0.0);
    let all = (0..(10.0 / STEP) as usize).map(move |_| {
        let now = angle;
        speed -= (G / LENGTH * f64::sin(angle) + 2.0 / 60.0 * speed) * STEP;
        angle += speed * STEP;
        now
    });
    let all: Vec<f64> = all.collect();
    move |t| all[(t / STEP).round() as usize]
}

/// Where the bob is, in pixels.
pub fn bob(degrees: f64) -> impl Fn(f64) -> Point {
    let angle = angles(degrees);
    move |t| {
        let (sine, cosine) = angle(t).sin_cos();
        Point::new(320.0, 100.0) + Point::new(sine, cosine) * (SCALE * LENGTH)
    }
}

pub fn pendulum(folder: &Path, degrees: f64) -> PathBuf {
    let path = folder.join(format!("pendulum {degrees}.mp4"));
    film(&path, 30.0, 180, bob(degrees));
    path
}

pub fn weight(t: f64) -> Point {
    let turn = (STIFFNESS / MASS).sqrt();
    Point::new(320.0, 240.0 + 50.0 * (turn * t).cos())
}

pub fn spring(folder: &Path) -> PathBuf {
    let path = folder.join("spring.mp4");
    film(&path, 60.0, 150, weight);
    path
}

/// A ball that is held for a sixth of a second and let go.
pub fn ball(t: f64) -> Point {
    let t = (t - HELD).max(0.0);
    Point::new(320.0, 60.0 + SCALE * G * t * t / 2.0)
}

pub const HELD: f64 = 1.0 / 6.0;

pub fn fall(folder: &Path, name: &str) -> PathBuf {
    let path = folder.join(name);
    film(&path, 120.0, 62, ball);
    path
}
