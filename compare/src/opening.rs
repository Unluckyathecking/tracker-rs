//! What opening a clip is made of, and what could be done at the same time.

use crate::ffmpeg::{Look, describe, glimpse, list, looking, milliseconds, run};
use crate::stages::SHOWN;
use anyhow::Result;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::Instant;
use tracker_core::video::{Video, find_ffmpeg};

pub fn parts(clip: &Path, video: &Video, add: &mut impl FnMut(&str, f64)) -> Result<()> {
    let mut idle = Command::new(find_ffmpeg()?);
    let idle = run(idle.arg("-version"))?.0;
    add("ffmpeg starting and stopping, ms", idle);
    let first = run(&mut describe(clip)?)?.0;
    add("open: describe first frame, ms", first);
    let (listing, listed) = run(&mut list(clip, Look::Usual)?)?;
    add("open: list times, ms", listing);
    let (usual, picture) = at_once(clip, video, Look::Usual)?;
    add("trial: first picture and times at once, ms", usual);
    let (short, other) = at_once(clip, video, Look::Short)?;
    add("trial: the same with a short look, ms", short);
    let (_, times) = run(&mut list(clip, Look::Short)?)?;
    let same = picture == other && listed.stdout == times.stdout;
    add("trial: short look gave the same, 1 is yes", f64::from(same));
    Ok(())
}

/// One run lists the times while another describes the first frame and hands over
/// its picture.
fn at_once(clip: &Path, video: &Video, look: Look) -> Result<(f64, Vec<u8>)> {
    let (width, height) = SHOWN.size(video.width, video.height);
    let filters = format!("scale={width}:{height},setsar=1,showinfo=checksum=0,format=rgba");
    let mut picture = looking(clip, "info", None, look)?;
    picture
        .args(["-fps_mode", "passthrough", "-vf", &filters])
        .args(["-f", "rawvideo", "-"]);
    let mut times = list(clip, look)?;
    let begun = Instant::now();
    let (listed, shown) = thread::scope(|scope| {
        let listing = scope.spawn(|| run(&mut times).map(|_| milliseconds(begun)));
        let shown = glimpse(&mut picture, SHOWN.bytes(width, height));
        (listing.join().expect("running does not panic"), shown)
    });
    let (shown, data) = shown?;
    Ok((shown.max(listed?), data))
}
