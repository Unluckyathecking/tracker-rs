//! Writing rendered clips, for examples, tests and benchmarks.

use super::run::{Running, Stop, everything};
use super::{VideoError, program};
use crate::image::Yuv;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    /// MPEG-4 part 2. Every ffmpeg can write it. Lower quality numbers are better.
    Mpeg4 { quality: u8 },
    /// Exact copies of the pictures.
    Lossless,
}

/// Write pictures at `rate` frames a second. `times` may replace the even
/// spacing with an ffmpeg `setpts` expression in seconds, where `N` counts frames.
pub fn encode(
    path: &Path,
    rate: f64,
    codec: Codec,
    times: Option<&str>,
    pictures: impl IntoIterator<Item = Yuv>,
) -> Result<(), VideoError> {
    encode_until(path, rate, codec, times, pictures, &Stop::default())
}

/// As [`encode`], but another thread may stop it. That may leave part of a file.
pub fn encode_until(
    path: &Path,
    rate: f64,
    codec: Codec,
    times: Option<&str>,
    pictures: impl IntoIterator<Item = Yuv>,
    stop: &Stop,
) -> Result<(), VideoError> {
    stop.check()?;
    let mut pictures = pictures.into_iter().peekable();
    let Some(first) = pictures.peek() else {
        return Err(VideoError::Unwritable("There are no pictures.".into()));
    };
    let size = format!("{}x{}", first.width, first.height);
    let spacing = match times {
        Some(seconds) => format!("settb=1/90000,setpts='({seconds})/TB'"),
        None => "null".into(),
    };
    let mut command = program::command()?;
    command
        .args(["-loglevel", "error", "-y", "-f", "rawvideo"])
        .args(["-pix_fmt", "yuv420p", "-s", &size])
        .args(["-r", &rate.to_string(), "-i", "pipe:0"])
        .args(["-vf", &spacing, "-enc_time_base", "1:90000"]);
    program::every_frame_once(&mut command, stop)?;
    match codec {
        Codec::Mpeg4 { quality } => {
            command.args(["-c:v", "mpeg4", "-q:v", &quality.to_string()]);
            // MPEG-4 part 2 cannot count in units finer than 1/65535 s.
            command.args(["-enc_time_base", "1:60000"]);
        }
        Codec::Lossless => {
            command.args(["-c:v", "ffv1"]);
        }
    }
    command
        .arg(std::path::absolute(path)?)
        .stdin(Stdio::piped());
    feed(&mut command, pictures.map(|picture| picture.data), stop)
}

/// Run ffmpeg on what it is handed, and wait until it has written its file.
pub(super) fn feed(
    command: &mut Command,
    pieces: impl Iterator<Item = Vec<u8>>,
    stop: &Stop,
) -> Result<(), VideoError> {
    let mut running = Running::start(command, stop, everything)?;
    let written = running.write(pieces)?;
    // ffmpeg's own message says more than a broken pipe does.
    let output = running.finish()?;
    if !output.succeeded {
        let reason = output.stderr.lines().last().unwrap_or_default().to_owned();
        return Err(VideoError::Unwritable(reason));
    }
    Ok(written?)
}
