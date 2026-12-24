//! Pictures drawn from a formula, without the reader's own interpolation.

use tracker_core::calibration::{Calibration, Mapping, Scale};
use tracker_core::image::Yuv;
use tracker_core::light::{Encoding, Matrix, Range};
use tracker_core::project::{Clip, Project};

pub const SD: Encoding = Encoding {
    matrix: Matrix::Bt601,
    range: Range::Limited,
};

fn byte(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

/// Stored values from a formula of place in pixels. Colour samples lie on every
/// other brightness column and midway between rows, as in most video.
pub fn draw(width: usize, height: usize, mut stored: impl FnMut(f64, f64) -> [f64; 3]) -> Yuv {
    let mut data = Vec::with_capacity(Yuv::byte_len(width, height));
    for y in 0..height {
        for x in 0..width {
            data.push(byte(stored(x as f64 + 0.5, y as f64 + 0.5)[0]));
        }
    }
    for plane in [1, 2] {
        for y in 0..height.div_ceil(2) {
            for x in 0..width.div_ceil(2) {
                let place = (2.0 * x as f64 + 0.5, 2.0 * y as f64 + 1.0);
                data.push(byte(stored(place.0, place.1)[plane]));
            }
        }
    }
    Yuv::new(width, height, data).unwrap()
}

/// Stored value for a grey from 0 to 255, in limited range.
pub fn grey(value: f64) -> [f64; 3] {
    [16.0 + value * 219.0 / 255.0, 128.0, 128.0]
}

/// A clip in which nothing is marked and no axes are placed.
pub fn untouched(width: usize, height: usize, scale: Option<Scale>) -> Project {
    let clip = Clip {
        name: "lamp.mp4".into(),
        width,
        height,
        frames: 10,
        rate: 30.0,
    };
    Project {
        calibration: Calibration {
            scale,
            ..Calibration::pixels(width, height)
        },
        ..Project::new(clip)
    }
}

pub fn in_pixels(width: usize, height: usize) -> Mapping {
    untouched(width, height, None).mapping().unwrap()
}
