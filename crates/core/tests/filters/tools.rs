//! Shared by the filter tests.

use tracker_core::filters::{Chain, Clip, Filter, FilterError, Player};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Noise, Pose, Scene};

pub fn clip_of(pictures: &[Yuv]) -> Clip {
    Clip {
        width: pictures[0].width,
        height: pictures[0].height,
        frames: pictures.len(),
    }
}

pub fn player(filters: &[Filter], pictures: &[Yuv]) -> Player {
    Player::new(Chain::new(filters, clip_of(pictures)).unwrap())
}

/// Filter one frame of a set of pictures, starting afresh.
pub fn filtered(filters: &[Filter], pictures: &[Yuv], index: usize) -> Yuv {
    let picture = player(filters, pictures).picture(index, |i| from(pictures, i));
    picture.unwrap().as_ref().clone()
}

pub fn from(pictures: &[Yuv], index: usize) -> Result<Yuv, FilterError> {
    Ok(pictures[index].clone())
}

/// A picture of random values.
pub fn grain(width: usize, height: usize, seed: u64) -> Yuv {
    let mut noise = Noise::new(seed);
    let bytes = Yuv::byte_len(width, height);
    let data = (0..bytes).map(|_| (noise.uniform() * 256.0) as u8);
    Yuv::new(width, height, data.collect()).unwrap()
}

/// A plain ball on a plain background, light on dark or dark on light.
pub fn plain(light: bool) -> Scene {
    let (ball, background) = if light { (200.0, 60.0) } else { (50.0, 190.0) };
    Scene {
        width: 160,
        height: 120,
        radius: 12.0,
        ball: [ball, 128.0, 128.0],
        marking: [ball, 128.0, 128.0],
        background: [background, 128.0, 128.0],
        texture: 0.0,
        ..Scene::default()
    }
}

pub fn at(scene: &Scene, centre: Point) -> Yuv {
    scene.render(Pose { centre, angle: 0.0 }, 0)
}

/// Places at many fractions of a pixel, all well inside a 160 x 120 picture.
pub fn places(count: usize) -> impl Iterator<Item = Point> {
    let mut noise = Noise::new(5);
    (0..count)
        .map(move |_| Point::new(50.0 + 60.0 * noise.uniform(), 40.0 + 40.0 * noise.uniform()))
}

/// A ball that differs from its background in colour as well as brightness.
pub fn coloured(radius: f64) -> Scene {
    Scene {
        radius,
        ball: [200.0, 90.0, 170.0],
        marking: [200.0, 90.0, 170.0],
        ..plain(true)
    }
}

/// The centre of whatever differs from a plain background, within `reach` of a
/// place. Each pixel counts by how much it differs.
pub fn centroid(picture: &Yuv, background: f64, near: Point, reach: f64) -> Point {
    centroid_in(picture, 0, background, near, reach)
}

/// The same in one plane. Each colour value covers two pixels by two.
pub fn centroid_in(picture: &Yuv, plane: usize, background: f64, near: Point, reach: f64) -> Point {
    let (values, width, _) = picture.plane(plane);
    let size = if plane == 0 { 1.0 } else { 2.0 };
    let (mut sum, mut weight) = (Point::default(), 0.0);
    for (k, value) in values.iter().enumerate() {
        let p = Point::new((k % width) as f64 + 0.5, (k / width) as f64 + 0.5) * size;
        if p.distance(near) < reach {
            let w = f64::from(*value) - background;
            sum = sum + p * w;
            weight += w;
        }
    }
    sum * (1.0 / weight)
}

/// Balls over a strong pattern, across the sizes and contrasts that the project
/// promises to track: 12 to 20 pixels in radius, and 80 grey levels or more. Each
/// comes with a frame without the ball.
pub fn patterned() -> Vec<(Scene, Scene)> {
    let mut scenes = Vec::new();
    for radius in [12.0, 20.0] {
        for contrast in [80.0, 140.0] {
            for light in [true, false] {
                let background = if light { 60.0 } else { 190.0 };
                let ball = if light {
                    background + contrast
                } else {
                    background - contrast
                };
                let scene = Scene {
                    radius,
                    ball: [ball, 128.0, 128.0],
                    marking: [ball, 128.0, 128.0],
                    background: [background, 128.0, 128.0],
                    texture: 12.0,
                    ..plain(light)
                };
                let empty = Scene {
                    radius: 0.0,
                    ..scene.clone()
                };
                scenes.push((scene, empty));
            }
        }
    }
    scenes
}
