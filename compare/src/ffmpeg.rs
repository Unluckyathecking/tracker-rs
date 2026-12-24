//! ffmpeg by itself, with the options the library gives it, to see what each part
//! of a stage costs.

use anyhow::{Context, Result, ensure};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::Instant;
use tracker_core::video::{MAX_PIXELS, find_ffmpeg};

const FORMATS: &str = "mov,mp4,matroska,webm,avi,mpegts,mpeg,asf,flv,ogg,gif";

pub fn milliseconds(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1e3
}

/// How much ffmpeg reads of a file to find out what is in it, before it starts on
/// the work asked for.
#[derive(Clone, Copy)]
pub enum Look {
    /// Up to 5 MB.
    Usual,
    Short,
}

/// ffmpeg reading a clip, from a time in seconds if one is given.
pub fn reading(clip: &Path, level: &str, from: Option<f64>) -> Result<Command> {
    looking(clip, level, from, Look::Usual)
}

pub fn looking(clip: &Path, level: &str, from: Option<f64>, look: Look) -> Result<Command> {
    let mut command = Command::new(find_ffmpeg()?);
    command
        .args(["-hide_banner", "-nostdin", "-nostats"])
        .args(["-loglevel", level, "-copyts"])
        .stdin(Stdio::null());
    if let Look::Short = look {
        command.args(["-probesize", "50000", "-analyzeduration", "0"]);
    }
    if let Some(seconds) = from {
        command
            .args(["-noaccurate_seek", "-seek_timestamp", "1"])
            .args(["-ss", &format!("{seconds:.6}")]);
    }
    command
        .args(["-protocol_whitelist", "file"])
        .args(["-max_pixels", &MAX_PIXELS.to_string()])
        .args(["-format_whitelist", FORMATS, "-i"])
        .arg(clip)
        .args(["-map", "0:v:0"]);
    Ok(command)
}

pub fn run(command: &mut Command) -> Result<(f64, Output)> {
    let begun = Instant::now();
    let output = command.output()?;
    let taken = milliseconds(begun);
    let said = String::from_utf8_lossy(&output.stderr);
    ensure!(output.status.success(), "ffmpeg failed: {said}");
    Ok((taken, output))
}

/// Read all its pictures into the same memory. Gives the time and how many.
pub fn drain(command: &mut Command, picture: usize) -> Result<(f64, usize)> {
    let begun = Instant::now();
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut said = child.stderr.take().context("no messages")?;
    let log = thread::spawn(move || said.read_to_end(&mut Vec::new()));
    let mut pictures = child.stdout.take().context("no pictures")?;
    let (mut buffer, mut count) = (vec![0; picture], 0);
    while pictures.read_exact(&mut buffer).is_ok() {
        count += 1;
    }
    ensure!(child.wait()?.success(), "ffmpeg failed");
    let taken = milliseconds(begun);
    log.join().expect("reading does not panic")?;
    Ok((taken, count))
}

/// Its first picture, after which it is stopped. Gives the time to that picture.
pub fn glimpse(command: &mut Command, picture: usize) -> Result<(f64, Vec<u8>)> {
    let begun = Instant::now();
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut said = child.stderr.take().context("no messages")?;
    let log = thread::spawn(move || said.read_to_end(&mut Vec::new()));
    let mut data = vec![0; picture];
    let mut pictures = child.stdout.take().context("no pictures")?;
    pictures.read_exact(&mut data)?;
    let taken = milliseconds(begun);
    child.kill()?;
    child.wait()?;
    log.join().expect("reading does not panic")?;
    Ok((taken, data))
}

/// Lists the time of every frame without decoding.
pub fn list(clip: &Path, look: Look) -> Result<Command> {
    let mut command = looking(clip, "error", None, look)?;
    command.args(["-c", "copy", "-f", "framecrc", "-"]);
    Ok(command)
}

/// Describes the first frame.
pub fn describe(clip: &Path) -> Result<Command> {
    let mut command = reading(clip, "info", None)?;
    command
        .args(["-vf", "showinfo=checksum=0", "-frames:v", "1"])
        .args(["-f", "null", "-"]);
    Ok(command)
}
