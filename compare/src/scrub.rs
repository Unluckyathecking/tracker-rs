//! Jumping to frames all over the clip, as when a slider is dragged.

use crate::ffmpeg::{milliseconds, reading, run};
use crate::stages::SHOWN;
use anyhow::{Context, Result};
use std::path::Path;
use std::time::Instant;
use tracker_core::video::{Picture, Video};

const JUMPS: usize = 20;

/// Small enough to keep a whole clip in memory.
const SMALL: Picture = Picture::Rgba { max_width: 640 };

pub fn jumping(clip: &Path, video: &Video, add: &mut impl FnMut(&str, f64)) -> Result<()> {
    let count = video.frame_count();
    let (mut now, mut closing, mut trial, mut same) = (vec![], vec![], vec![], 0);
    for jump in 1..=JUMPS {
        // Spread over the clip in no particular order.
        let frame = jump * 7919 % count;
        let begun = Instant::now();
        let mut frames = video.frames(frame, SHOWN)?;
        let picture = frames.next().context("no picture")??;
        now.push(milliseconds(begun));
        let begun = Instant::now();
        drop(frames);
        closing.push(milliseconds(begun));
        let (taken, data) = only(clip, video, frame)?;
        trial.push(taken);
        same += usize::from(data == picture.data);
    }
    add("jump to a frame, ms", middle(&mut now));
    add(
        "slowest of 20 jumps, ms",
        now.iter().copied().fold(0.0, f64::max),
    );
    add("stop decoding after a jump, ms", middle(&mut closing));
    add(
        "trial: jump, converting only the frame shown, ms",
        middle(&mut trial),
    );
    add(
        "trial: jumps that gave the same picture, of 20",
        same as f64,
    );
    add(
        "next picture from a running decoder, ms",
        next(video, SHOWN)?,
    );
    let (width, height) = SMALL.size(video.width, video.height);
    let small = next(video, SMALL)? * count as f64;
    add("trial: small copies of every frame, ms", small);
    let megabytes = (count * SMALL.bytes(width, height)) as f64 / 1e6;
    add("trial: memory for the small copies, MB", megabytes);
    Ok(())
}

pub fn middle(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let half = values.len() / 2;
    if values.len() % 2 == 0 {
        (values[half - 1] + values[half]) / 2.0
    } else {
        values[half]
    }
}

/// Mean time for each picture of the whole clip.
fn next(video: &Video, picture: Picture) -> Result<f64> {
    let begun = Instant::now();
    for frame in video.frames(0, picture)? {
        frame?;
    }
    Ok(milliseconds(begun) / video.frame_count() as f64)
}

/// The same picture, but those decoded on the way to it are neither resized nor
/// handed over.
fn only(clip: &Path, video: &Video, frame: usize) -> Result<(f64, Vec<u8>)> {
    let time = video.time(frame);
    let (width, height) = SHOWN.size(video.width, video.height);
    // Half a frame early, as times are rounded.
    let from = time - 0.5 / video.rate();
    let filters = format!(
        "select='gte(t,{from:.6})',scale={width}:{height},setsar=1,showinfo=checksum=0,format=rgba"
    );
    let mut command = reading(clip, "info", (frame > 0).then_some(time))?;
    command
        .args(["-fps_mode", "passthrough", "-vf", &filters])
        .args(["-frames:v", "1", "-f", "rawvideo", "-"]);
    let (taken, output) = run(&mut command)?;
    Ok((taken, output.stdout))
}
