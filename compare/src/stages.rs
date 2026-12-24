//! Each stage on one clip, timed by itself.

use crate::clips::Track;
use crate::ffmpeg::{describe, drain, list, milliseconds, reading, run, together};
use crate::scrub;
use anyhow::{Context, Result, ensure};
use std::hint::black_box;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};
use tracker_core::follow::{Follower, Run, Target};
use tracker_core::kinematics::{DEFAULT_WINDOW, Sample, State, differentiate};
use tracker_core::project::Mark;
use tracker_core::track::Miss;
use tracker_core::video::{Frame, Picture, Video};

/// A picture for a window.
pub const SHOWN: Picture = Picture::Rgba { max_width: 1280 };

/// Pictures held at once when following is timed without decoding.
const BLOCK: usize = 32;

pub type Rows = Vec<(String, f64)>;
type Found = Vec<Result<Mark, Miss>>;

pub fn once(clip: &Path) -> Result<Rows> {
    let mut rows = Rows::new();
    let mut add = |name: &str, value: f64| rows.push((name.to_owned(), value));
    // These come first, as the first use of ffmpeg asks it which options it has.
    let begun = Instant::now();
    let video = Video::open(clip)?;
    add("open, ms", milliseconds(begun));
    add("open to first picture shown, ms", first(&video, begun)?);
    add(
        "first picture once open, ms",
        first(&video, Instant::now())?,
    );
    parts_of_opening(clip, &video, &mut add)?;
    decoding(clip, &video, &mut add)?;
    following(&video, &mut add)?;
    scrub::jumping(clip, &video, &mut add)?;
    Ok(rows)
}

/// Milliseconds since `begun` when the first picture arrives.
fn first(video: &Video, begun: Instant) -> Result<f64> {
    let mut frames = video.frames(0, SHOWN)?;
    frames.next().context("no picture")??;
    Ok(milliseconds(begun))
}

fn parts_of_opening(clip: &Path, video: &Video, add: &mut impl FnMut(&str, f64)) -> Result<()> {
    let mut idle = std::process::Command::new(tracker_core::video::find_ffmpeg()?);
    add(
        "ffmpeg starting and stopping, ms",
        run(idle.arg("-version"))?.0,
    );
    add(
        "open: describe first frame, ms",
        run(&mut describe(clip)?)?.0,
    );
    add("open: list times, ms", run(&mut list(clip)?)?.0);
    let both = together(&mut describe(clip)?, &mut list(clip)?)?;
    add("trial: both at once, ms", both);
    // One run can describe the first frame and hand over its picture.
    let (width, height) = SHOWN.size(video.width, video.height);
    let filters = format!("scale={width}:{height},setsar=1,showinfo=checksum=0,format=rgba");
    let mut picture = reading(clip, "info", None)?;
    picture
        .args(["-vf", &filters, "-frames:v", "1"])
        .args(["-f", "rawvideo", "-"]);
    let shown = together(&mut picture, &mut list(clip)?)?;
    add("trial: first picture and times at once, ms", shown);
    Ok(())
}

fn decoding(clip: &Path, video: &Video, add: &mut impl FnMut(&str, f64)) -> Result<()> {
    let count = video.frame_count();
    let bytes = Picture::Yuv.bytes(video.width, video.height);
    let mut alone = reading(clip, "error", None)?;
    alone.args(["-fps_mode", "passthrough", "-f", "null", "-"]);
    add("ffmpeg alone, pictures thrown away, ms", run(&mut alone)?.0);
    let filters = ["format=yuv420p", "showinfo=checksum=0,format=yuv420p"];
    let names = [
        "ffmpeg, pictures piped, ms",
        "ffmpeg, piped and described, ms",
    ];
    for (filters, name) in filters.into_iter().zip(names) {
        let mut piped = reading(clip, "info", None)?;
        piped
            .args(["-fps_mode", "passthrough", "-vf", filters])
            .args(["-f", "rawvideo", "-"]);
        let (taken, got) = drain(&mut piped, bytes)?;
        ensure!(got == count, "{got} pictures of {count}");
        add(name, taken);
    }
    let begun = Instant::now();
    let mut got = 0;
    for frame in video.frames(0, Picture::Yuv)? {
        black_box(frame?);
        got += 1;
    }
    add("decode, ms", milliseconds(begun));
    ensure!(got == count, "{got} pictures of {count}");
    Ok(())
}

fn following(video: &Video, add: &mut impl FnMut(&str, f64)) -> Result<()> {
    let track = Track::new(video.width, video.height);
    let target = Target {
        at: track.at(0.0),
        radius: None,
    };
    let (alone, found) = follow_alone(video, target)?;
    add("follow, ms", alone);

    let begun = Instant::now();
    let run = Run::start(video, 0, usize::MAX, target, 1)?;
    let steps = run
        .map(|step| step.map(|s| s.found))
        .collect::<Result<Found, _>>()?;
    add("decode and follow, ms", milliseconds(begun));
    ensure!(steps == found, "following gave two answers");

    let (total, waited, steps) = follow_watched(video, target)?;
    add("decode and follow without a spare copy, ms", total);
    add("of which waiting for a picture, %", 100.0 * waited / total);
    ensure!(steps == found, "following gave two answers");

    let samples: Vec<Sample> = found.iter().flatten().map(sample).collect();
    const TIMES: u32 = 200;
    let begun = Instant::now();
    for _ in 0..TIMES {
        black_box(differentiate(black_box(&samples), DEFAULT_WINDOW));
    }
    add(
        "work out motion, ms",
        milliseconds(begun) / f64::from(TIMES),
    );
    let states = differentiate(&samples, DEFAULT_WINDOW);
    accuracy(&track, &found, &states, add);
    Ok(())
}

fn sample(mark: &Mark) -> Sample {
    Sample {
        time: mark.time,
        position: mark.pixel,
        cov: mark.cov,
    }
}

fn start(frame: Frame, target: Target) -> Result<(Follower, Found)> {
    let time = frame.time;
    let picture = frame.into_yuv().context("odd picture")?;
    let (follower, mark) = Follower::start(&picture, time, target, 1)?;
    Ok((follower, vec![Ok(mark)]))
}

/// Following only: pictures are decoded in blocks while the clock is stopped.
fn follow_alone(video: &Video, target: Target) -> Result<(f64, Found)> {
    let mut frames = video.frames(0, Picture::Yuv)?;
    let frame = frames.next().context("no picture")??;
    let begun = Instant::now();
    let (mut follower, mut found) = start(frame, target)?;
    let mut taken = milliseconds(begun);
    loop {
        let block = frames.by_ref().take(BLOCK).collect::<Result<Vec<_>, _>>()?;
        if block.is_empty() {
            return Ok((taken, found));
        }
        // Until ffmpeg has filled the queue and is waiting.
        thread::sleep(Duration::from_millis(250));
        let begun = Instant::now();
        for frame in block {
            let time = frame.time;
            let picture = frame.into_yuv().context("odd picture")?;
            found.push(follower.step(picture, time));
        }
        taken += milliseconds(begun);
    }
}

/// As [`Run`] does it, but each picture is handed on, not copied. Gives the whole
/// time, and how much of it went on waiting for pictures.
fn follow_watched(video: &Video, target: Target) -> Result<(f64, f64, Found)> {
    let begun = Instant::now();
    let mut frames = video.frames(0, Picture::Yuv)?;
    let frame = frames.next().context("no picture")??;
    let mut waited = milliseconds(begun);
    let (mut follower, mut found) = start(frame, target)?;
    loop {
        let asked = Instant::now();
        let next = frames.next();
        waited += milliseconds(asked);
        let Some(frame) = next else {
            return Ok((milliseconds(begun), waited, found));
        };
        let frame = frame?;
        let time = frame.time;
        let picture = frame.into_yuv().context("odd picture")?;
        found.push(follower.step(picture, time));
    }
}

fn accuracy(track: &Track, found: &Found, states: &[State], add: &mut impl FnMut(&str, f64)) {
    let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len() as f64;
    let off: Vec<f64> = found
        .iter()
        .flatten()
        .map(|m| m.pixel.distance(track.at(m.time)))
        .collect();
    let squares: Vec<f64> = off.iter().map(|d| d * d).collect();
    add("frames", found.len() as f64);
    add("frames missed", (found.len() - off.len()) as f64);
    add("typical error of position, px", mean(&squares).sqrt());
    add(
        "worst error of position, px",
        off.iter().copied().fold(0.0, f64::max),
    );
    let (mut wrong, mut size) = (0.0, 0.0);
    for state in states {
        let truth = track.acceleration(state.time);
        if let Some(a) = state.acceleration {
            wrong += (a.x.value - truth.x).powi(2) + (a.y.value - truth.y).powi(2);
            size += truth.length().powi(2);
        }
    }
    add(
        "typical error of acceleration, %",
        100.0 * (wrong / size).sqrt(),
    );
}
