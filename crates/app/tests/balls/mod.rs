//! A clip with two balls.

use std::path::{Path, PathBuf};
use tracker_core::geom::Point;
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, encode};

/// Two balls that look different, each where `places` says at a time in seconds.
pub fn two_balls(folder: &Path, frames: usize, places: impl Fn(f64) -> [Point; 2]) -> PathBuf {
    let path = folder.join("two balls.mp4");
    let light = Scene::default();
    let dark = Scene {
        ball: [35.0, 160.0, 90.0],
        marking: [210.0, 128.0, 128.0],
        ..Scene::default()
    };
    let away = Pose {
        centre: Point::new(-100.0, -100.0),
        angle: 0.0,
    };
    let empty = light.render(away, 0);
    let pictures = (0..frames).map(|frame| {
        let [one, other] = places(frame as f64 / 60.0);
        let still = |centre| Pose { centre, angle: 0.3 };
        let mut picture = light.render(still(one), 0);
        let second = dark.render(still(other), 0);
        let both = picture.data.iter_mut().zip(&second.data).zip(&empty.data);
        for ((at, second), empty) in both {
            if second != empty {
                *at = *second;
            }
        }
        picture
    });
    encode(&path, 60.0, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
    path
}
