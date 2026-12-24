//! Pictures of a lamp's spectrum, and reading them along a track.

use crate::picture::{SD, draw, grey};
use tracker_core::calibration::Calibration;
use tracker_core::geom::{Measured, Point};
use tracker_core::image::Yuv;
use tracker_core::light::{Line, Profile, profile};
use tracker_core::synth::Noise;

/// Where the drawn lines of light are measured from, and which way.
#[derive(Clone, Copy)]
pub struct Track {
    pub from: Point,
    pub angle: f64,
}

/// Bell-shaped lines of light across a track: distance along it, height, spread.
pub fn lamp(
    size: (usize, usize),
    track: Track,
    lines: &[(f64, f64, f64)],
    noise: f64,
    rng: &mut Noise,
) -> Yuv {
    let (sin, cos) = track.angle.sin_cos();
    draw(size.0, size.1, |x, y| {
        let along = (x - track.from.x) * cos + (y - track.from.y) * sin;
        let bell = |(at, height, spread): &(f64, f64, f64)| {
            height * (-0.5 * ((along - at) / spread).powi(2)).exp()
        };
        let level = 25.0 + 0.05 * along + lines.iter().map(bell).sum::<f64>();
        // White is the brightest a camera can store.
        grey((level + noise * rng.gaussian()).min(255.0))
    })
}

pub fn read(image: &Yuv, track: Track, length: f64, width: f64) -> Profile {
    let (sin, cos) = track.angle.sin_cos();
    let line = Line {
        from: track.from,
        to: track.from + Point::new(cos, sin) * length,
        width,
    };
    let mapping = Calibration::pixels(image.width, image.height)
        .mapping()
        .unwrap();
    profile(image, SD, &line, &mapping).unwrap()
}

pub fn agrees(found: Measured, truth: f64) {
    let miss = (found.value - truth).abs();
    assert!(miss < 3.5 * found.sigma, "{found:?} is not {truth}");
}

pub fn says(notes: &[String], words: &str) -> bool {
    notes.iter().any(|note| note.contains(words))
}

pub const LEVEL: Track = Track {
    from: Point::new(0.5, 12.0),
    angle: 0.0,
};

pub const SLANTED: Track = Track {
    from: Point::new(8.3, 9.1),
    angle: 0.43,
};

/// Evenly spaced fringes between black and `height`, the first at `first`.
pub fn fringes(width: usize, first: f64, apart: f64, noise: f64, rng: &mut Noise) -> Yuv {
    draw(width, 24, |x, _| {
        let turn = std::f64::consts::PI * (x - LEVEL.from.x - first) / apart;
        grey(25.0 + 150.0 * turn.cos().powi(2) + noise * rng.gaussian())
    })
}
