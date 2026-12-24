//! Makes clips of known motion, and writes down what the desktop version sees in
//! any clip, for browsers to be compared with.
//!
//! `clips make <folder>` or `clips read <clip>...`

use std::error::Error;
use std::path::Path;
use tracker_core::follow::{Follower, Target};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, Picture, Video, encode};

const FRAMES: usize = 120;
/// Blocks across and down whose means stand for each plane of a picture. They are
/// smaller than the ball, so any movement shows.
const GRID: (usize, usize) = (48, 27);

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.split_first() {
        Some((what, [folder])) if what == "make" => make(Path::new(folder)),
        Some((what, clips)) if what == "read" => clips.iter().try_for_each(|c| read(c.as_ref())),
        _ => Err("Say `make <folder>` or `read <clip>...`".into()),
    }
}

/// A ball thrown across the picture, moving in every frame.
fn pose(frame: usize) -> Pose {
    let t = frame as f64 / 60.0;
    Pose {
        centre: Point::new(120.3 + 820.0 * t, 900.6 - 1500.0 * t + 760.0 * t * t),
        angle: 3.0 * t,
    }
}

fn make(folder: &Path) -> Result<(), Box<dyn Error>> {
    let scene = Scene {
        width: 1920,
        height: 1080,
        radius: 42.0,
        // Colours that red, green and blue can hold, as a browser may pass through them.
        ball: [170.0, 96.0, 168.0],
        background: [90.0, 146.0, 110.0],
        ..Scene::default()
    };
    let uneven = "(N+0.3*sin(1.7*N))/60";
    for (name, times) in [("even.nut", None), ("uneven.nut", Some(uneven))] {
        let pictures = (0..FRAMES).map(|k| scene.render(pose(k), k as u64));
        encode(&folder.join(name), 60.0, Codec::Lossless, times, pictures)?;
    }
    Ok(())
}

fn read(path: &Path) -> Result<(), Box<dyn Error>> {
    let video = Video::open(path)?;
    let times: Vec<_> = (0..video.frame_count()).map(|i| video.time(i)).collect();
    let (mut blocks, mut places) = (Vec::new(), Vec::new());
    let mut following: Option<(Follower, [f64; 3])> = None;
    for frame in video.frames(0, Picture::Yuv)? {
        let frame = frame?;
        let time = frame.time;
        let image = frame.into_yuv().ok_or("no picture")?;
        blocks.push([0, 1, 2].map(|plane| means(image.plane(plane))));
        let mark = if let Some((follower, _)) = &mut following {
            follower.step(image, time).ok()
        } else {
            let at = ball(&image);
            let (follower, mark) = Follower::start(&image, time, Target { at, radius: None }, 0)?;
            following = Some((follower, [mark.pixel.x, mark.pixel.y, mark.radius]));
            Some(mark)
        };
        places.push(mark.map_or(vec![], |mark| vec![mark.pixel.x, mark.pixel.y]));
    }
    let (_, clicked) = following.ok_or("no frames")?;
    let truth = truth(path, places.len());
    // Lists of numbers look the same in Rust and JSON.
    let (width, height) = (video.width, video.height);
    let text = format!(
        "{{\"width\":{width},\"height\":{height},\"times\":{times:?},\"blocks\":{blocks:?},\
         \"clicked\":{clicked:?},\"places\":{places:?},\"truth\":{truth:?}}}"
    );
    std::fs::write(path.with_added_extension("json"), text)?;
    Ok(())
}

/// Where the ball really was, for clips shown as they were drawn.
fn truth(path: &Path, frames: usize) -> Vec<[f64; 2]> {
    let name = path.to_string_lossy();
    let is = |how: &str| name.contains(how);
    if is("turned") || is("mirrored") || is("cropped") {
        return Vec::new();
    }
    // All but one of the clips that are cut are cut at the front.
    let first = if is("trimmed") { 0 } else { FRAMES - frames };
    let centre = |k| pose(k).centre;
    (first..first + frames)
        .map(|k| [centre(k).x, centre(k).y])
        .collect()
}

/// About where the ball is, as the only bright thing.
fn ball(image: &Yuv) -> Point {
    let bright = (0..image.width * image.height).filter(|i| image.data[*i] > 130);
    let places = bright.map(|i| ((i % image.width) as f64, (i / image.width) as f64));
    let (x, y, n) = places.fold((0.0, 0.0, 0.0), |(a, b, n), (x, y)| (a + x, b + y, n + 1.0));
    // The middle of pixel k is half a pixel in.
    Point::new(x / n + 0.5, y / n + 0.5)
}

/// Mean value in each block of a plane, row by row.
fn means((data, width, height): (&[u8], usize, usize)) -> Vec<f64> {
    let (across, down) = GRID;
    let columns = |i: usize| i * width / across;
    let rows = |i: usize| i * height / down;
    let block = |i: usize| {
        let (x, y) = (i % across, i / across);
        let row = |y: usize| &data[y * width..][columns(x)..columns(x + 1)];
        let values = (rows(y)..rows(y + 1)).flat_map(row);
        let (sum, count) = values.fold((0, 0), |(s, n), v| (s + u64::from(*v), n + 1));
        (sum as f64 / f64::from(count) * 1000.0).round() / 1000.0
    };
    (0..across * down).map(block).collect()
}
