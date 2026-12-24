//! A made-up clip of a thrown ball, for trying the program and testing it.

use crate::geom::Point;
use crate::image::Yuv;
use crate::synth::{Pose, Scene};
use crate::video::{Codec, Stop, VideoError, encode_until};
use std::path::Path;

pub const G: f64 = 9.81;
pub const FRAMES: usize = 60;
/// Ends of the white rod in the picture, which is one metre long.
pub const ROD: (Point, Point) = (Point::new(33.0, 410.0), Point::new(33.0, 150.0));

const RATE: f64 = 60.0;
const PIXELS_PER_METRE: f64 = 260.0;
const ROD_WIDTH: usize = 6;

/// Time of a frame in seconds. Phones do not space theirs evenly either.
pub fn time(frame: usize) -> f64 {
    let n = frame as f64;
    (n + 0.3 * (1.7 * n).sin()) / RATE
}

/// Metres right of and above the start.
pub fn place(t: f64) -> Point {
    Point::new(1.6 * t, 0.5 * G * t - 0.5 * G * t * t)
}

/// Where the middle of the ball is in the picture.
pub fn pixel(t: f64) -> Point {
    let p = place(t);
    Point::new(
        80.3 + PIXELS_PER_METRE * p.x,
        400.6 - PIXELS_PER_METRE * p.y,
    )
}

/// The ball in a frame.
pub fn pose(frame: usize) -> Pose {
    let t = time(frame);
    Pose {
        centre: pixel(t),
        angle: 5.0 * t,
    }
}

pub fn write(path: &Path) -> Result<(), VideoError> {
    film(path, picture, &Stop::default())
}

/// The same throw in another scene, until another thread stops it. `picture` draws
/// the ball in a pose, with a seed for the noise.
pub fn film(
    path: &Path,
    picture: impl Fn(Pose, u64) -> Yuv,
    stop: &Stop,
) -> Result<(), VideoError> {
    let pictures = (0..FRAMES).map(|frame| picture(pose(frame), frame as u64));
    let times = format!("(N+0.3*sin(1.7*N))/{RATE}");
    encode_until(
        path,
        RATE,
        Codec::Mpeg4 { quality: 3 },
        Some(&times),
        pictures,
        stop,
    )
}

fn picture(pose: Pose, seed: u64) -> Yuv {
    let scene = Scene {
        noise: 2.0,
        ..Scene::default()
    };
    with_rod(scene.render(pose, seed))
}

fn with_rod(mut image: Yuv) -> Yuv {
    let left = ROD.0.x as usize - ROD_WIDTH / 2;
    for row in ROD.1.y as usize..ROD.0.y as usize {
        let start = row * image.width + left;
        image.data[start..start + ROD_WIDTH].fill(230);
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Other tests and saved projects depend on these pictures, so they are drawn
    /// again here from numbers written out in full.
    #[test]
    fn the_pictures_stay_as_they_were() {
        for frame in [0, 1, 17, 42, 59] {
            let n = frame as f64;
            let t = (n + 0.3 * (1.7 * n).sin()) / 60.0;
            let (x, y) = (1.6 * t, 0.5 * 9.81 * t - 0.5 * 9.81 * t * t);
            let pose = Pose {
                centre: Point::new(80.3 + 260.0 * x, 400.6 - 260.0 * y),
                angle: 5.0 * t,
            };
            let scene = Scene {
                width: 640,
                height: 480,
                radius: 14.0,
                ball: [200.0, 128.0, 128.0],
                marking: [60.0, 128.0, 128.0],
                background: [90.0, 128.0, 128.0],
                texture: 12.0,
                noise: 2.0,
                post: None,
            };
            let mut expected = scene.render(pose, frame as u64);
            for row in 150..410 {
                expected.data[row * 640 + 30..row * 640 + 36].fill(230);
            }
            assert!(
                picture(super::pose(frame), frame as u64) == expected,
                "{frame}"
            );
        }
    }
}
