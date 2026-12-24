//! Clips that are harder than the sample.

use std::path::{Path, PathBuf};
use tracker_core::demo;
use tracker_core::geom::Point;
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, encode};

/// The sample throw, going behind a post for a third of a second.
pub fn hidden(folder: &Path) -> PathBuf {
    let path = folder.join("behind a post.mp4");
    let scene = Scene {
        noise: 2.0,
        post: Some((240.0, 370.0)),
        ..Scene::default()
    };
    let pictures = (0..demo::FRAMES).map(|frame| {
        let t = frame as f64 / 60.0;
        let (centre, angle) = (demo::pixel(t), 5.0 * t);
        scene.render(Pose { centre, angle }, frame as u64)
    });
    encode(&path, 60.0, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
    path
}

/// The ball of the sample before it is thrown, for a second. Then it is gone for half a
/// second.
pub fn at_rest(folder: &Path) -> PathBuf {
    let path = folder.join("at rest.mp4");
    let scene = Scene {
        noise: 2.0,
        ..Scene::default()
    };
    let pictures = (0..90).map(|frame| {
        let centre = if frame < 60 {
            demo::pixel(0.0)
        } else {
            Point::new(-500.0, 0.0)
        };
        scene.render(Pose { centre, angle: 0.0 }, frame)
    });
    encode(&path, 60.0, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
    path
}

/// A throw as a phone held upright films it, 240 frames a second.
pub mod phone {
    use super::{Codec, Path, PathBuf, Point, Pose, Scene, demo, encode};
    use tracker_core::image::Yuv;

    pub const FRAMES: usize = 290;
    pub const PIXELS_PER_METRE: f64 = 700.0;
    const RATE: f64 = 240.0;
    const SIZE: (usize, usize) = (1080, 1920);
    /// Side of the square drawn around the ball. Drawing it all takes minutes.
    const PATCH: usize = 120;

    pub fn pixel(t: f64) -> Point {
        let up = 6.0 * t - 0.5 * demo::G * t * t;
        Point::new(
            150.0 + 0.9 * PIXELS_PER_METRE * t,
            1700.0 - PIXELS_PER_METRE * up,
        )
    }

    pub fn write(folder: &Path) -> PathBuf {
        let path = folder.join("phone.mp4");
        let pictures = (0..FRAMES).map(|frame| picture(frame as f64 / RATE));
        let codec = Codec::Mpeg4 { quality: 3 };
        encode(&path, RATE, codec, None, pictures).unwrap();
        path
    }

    fn picture(t: f64) -> Yuv {
        let scene = Scene {
            width: PATCH,
            height: PATCH,
            radius: 40.0,
            texture: 0.0,
            ..Scene::default()
        };
        let at = pixel(t);
        // Even, so that the colour planes line up.
        let corner = |at: f64| (at as usize - PATCH / 2) / 2 * 2;
        let (left, top) = (corner(at.x), corner(at.y));
        let centre = Point::new(at.x - left as f64, at.y - top as f64);
        let patch = scene.render(
            Pose {
                centre,
                angle: 5.0 * t,
            },
            0,
        );
        // The ball has no colour, so only the brightness plane differs.
        let (width, height) = SIZE;
        let mut data = vec![128; Yuv::byte_len(width, height)];
        data[..width * height].fill(scene.background[0] as u8);
        for (y, row) in patch.data.chunks(PATCH).take(PATCH).enumerate() {
            let start = (top + y) * width + left;
            data[start..start + PATCH].copy_from_slice(row);
        }
        Yuv {
            width,
            height,
            data,
        }
    }
}
