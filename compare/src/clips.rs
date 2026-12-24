//! Clips of a ball on a known path.

use anyhow::{Context, Result, ensure};
use std::f64::consts::TAU;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::find_ffmpeg;

const RATE: f64 = 60.0;
/// Seconds for one lap of a figure of eight.
const LAP: f64 = 5.0;

pub struct Size {
    pub name: &'static str,
    width: usize,
    height: usize,
    /// Millions of bits a second, about what phones use at 60 frames a second.
    megabits: u32,
}

pub const SIZES: [Size; 3] = [
    Size {
        name: "640x480",
        width: 640,
        height: 480,
        megabits: 5,
    },
    Size {
        name: "1920x1080",
        width: 1920,
        height: 1080,
        megabits: 24,
    },
    Size {
        name: "3840x2160",
        width: 3840,
        height: 2160,
        megabits: 80,
    },
];

/// Where the ball is, in proportion to the height of the picture.
pub struct Track {
    /// In the middle of a pixel, so that a click can be put exactly on it.
    start: Point,
    scale: f64,
}

impl Track {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            start: Point::new((width / 2) as f64 + 0.5, (height / 2) as f64 + 0.5),
            scale: height as f64 / 480.0,
        }
    }

    pub fn at(&self, time: f64) -> Point {
        let turn = TAU * time / LAP;
        let away = Point::new(220.0 * turn.sin(), 120.0 * (2.0 * turn).sin());
        self.start + away * self.scale
    }

    pub fn acceleration(&self, time: f64) -> Point {
        let rate = TAU / LAP;
        let turn = rate * time;
        let shape = Point::new(-220.0 * turn.sin(), -480.0 * (2.0 * turn).sin());
        shape * (self.scale * rate * rate)
    }
}

/// Write every clip to a folder, each with its true path beside it.
pub fn make(folder: &Path, frames: usize) -> Result<()> {
    fs::create_dir_all(folder)?;
    for size in &SIZES {
        let clip = folder.join(size.name).with_extension("mp4");
        encode(size, &clip, frames)?;
        let track = Track::new(size.width, size.height);
        let mut truth = String::from("frame,seconds,x,y\n");
        for frame in 0..frames {
            let time = frame as f64 / RATE;
            let Point { x, y } = track.at(time);
            writeln!(truth, "{frame},{time:.6},{x:.4},{y:.4}")?;
        }
        fs::write(clip.with_extension("csv"), truth)?;
        let bits = 8.0 * fs::metadata(&clip)?.len() as f64;
        let rate = bits / 1e6 * RATE / frames as f64;
        println!("{}: {frames} frames, {rate:.1} Mbit/s", size.name);
    }
    Ok(())
}

fn encode(size: &Size, clip: &Path, frames: usize) -> Result<()> {
    let mut child = Command::new(find_ffmpeg()?)
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "rawvideo", "-pix_fmt", "yuv420p"])
        .args(["-s", &format!("{}x{}", size.width, size.height)])
        .args(["-r", &RATE.to_string(), "-i", "pipe:0"])
        .args(["-c:v", "libx264", "-preset", "medium"])
        .args(["-b:v", &format!("{}M", size.megabits), "-g", "60"])
        .arg(clip)
        .stdin(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().context("ffmpeg takes no pictures")?;
    let together = thread::available_parallelism()?.get();
    for first in (0..frames).step_by(together) {
        for picture in draw(size, first..(first + together).min(frames)) {
            input.write_all(&picture.data)?;
        }
    }
    drop(input);
    ensure!(child.wait()?.success(), "ffmpeg could not write the clip");
    Ok(())
}

fn draw(size: &Size, frames: std::ops::Range<usize>) -> Vec<Yuv> {
    let track = Track::new(size.width, size.height);
    let scene = Scene {
        width: size.width,
        height: size.height,
        radius: 14.0 * track.scale,
        noise: 2.0,
        ..Scene::default()
    };
    let one = |frame: usize| {
        let centre = track.at(frame as f64 / RATE);
        scene.render(Pose { centre, angle: 0.0 }, frame as u64)
    };
    thread::scope(|scope| {
        let drawing: Vec<_> = frames.map(|f| scope.spawn(move || one(f))).collect();
        drawing
            .into_iter()
            .map(|d| d.join().expect("drawing does not panic"))
            .collect()
    })
}
