//! Opening a file with ffmpeg: its size and the time of every frame.

use super::decode::Ffmpeg;
use super::log::{FrameInfo, Line, parse, ratio, says_hdr};
use super::{Ratio, Times, Video, VideoError, program, shown_size};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

impl Video {
    /// Read the frame times, without decoding where possible, and the shape of
    /// the first picture.
    pub fn open(path: &Path) -> Result<Self, VideoError> {
        if !path.is_file() {
            return Err(VideoError::NoFile(path.display().to_string()));
        }
        let (first, hdr) = first_frame(path)?;
        let size = shown_size(first.width, first.height, first.pixel_shape)?;
        // Times the file does not state are worked out by decoding from the start,
        // and decoding from anywhere else could give others.
        let (listed, stated) = match stated_times(path)? {
            Some(listed) => (listed, true),
            None => (decoded_times(path)?, false),
        };
        let times = Times::new(listed.base, listed.pts)
            .ok_or_else(|| VideoError::Unreadable("It holds no frames.".into()))?;
        let source = Ffmpeg {
            stretched: size.0 != first.width,
            can_seek: stated,
        };
        let mut video = Self::new(path.to_owned(), size, times, Arc::new(source));
        video.hdr = hdr;
        Ok(video)
    }
}

/// Times as the file lists them, in any order.
struct Listed {
    base: Ratio,
    pts: Vec<i64>,
}

fn last_line(text: &str) -> String {
    text.lines().last().unwrap_or_default().trim().to_owned()
}

/// A run of ffmpeg on this file, up to the choice of output.
fn reading(path: &Path, level: &str) -> Result<Command, VideoError> {
    let mut command = program::command()?;
    command.args(["-loglevel", level, "-copyts"]);
    program::read_from(&mut command, path)?;
    command.args(["-map", "0:v:0"]);
    Ok(command)
}

/// Copy the packets to a text listing of their times. `None` if any is missing,
/// as in AVI files that store frames out of order.
fn stated_times(path: &Path) -> Result<Option<Listed>, VideoError> {
    let output = reading(path, "error")?
        .args(["-c", "copy", "-f", "framecrc", "-"])
        .output()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let base = text
        .lines()
        .find_map(|l| ratio(l.strip_prefix("#tb 0:")?, '/'));
    let Some(base) = base else {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(VideoError::Unreadable(last_line(&reason)));
    };
    let pts: Option<Vec<i64>> = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(packet)
        .map(|p| (p != i64::MIN).then_some(p))
        .collect();
    Ok(pts.map(|pts| Listed { base, pts }))
}

/// Time of one listed packet, unless it is only there to help decode others, as
/// the frames cut off a trimmed clip are.
fn packet(line: &str) -> Option<i64> {
    const HIDDEN: u32 = 4;
    let mut fields = line.split(',').map(str::trim);
    let pts = fields.nth(2)?.parse().ok()?;
    let flags = fields
        .find_map(|f| f.strip_prefix("F=0x"))
        .and_then(|f| u32::from_str_radix(f, 16).ok())
        .unwrap_or(0);
    (flags & HIDDEN == 0).then_some(pts)
}

/// Decode everything and note when each frame is shown.
fn decoded_times(path: &Path) -> Result<Listed, VideoError> {
    let mut command = reading(path, "info")?;
    program::every_frame_once(&mut command);
    let output = command
        .args(["-vf", "showinfo=checksum=0", "-f", "null", "-"])
        .output()?;
    let text = String::from_utf8_lossy(&output.stderr);
    let lines = || text.lines().filter_map(parse);
    let base = lines().find_map(|l| match l {
        Line::TimeBase(base) => Some(base),
        Line::Frame(_) => None,
    });
    let pts: Option<Vec<i64>> = lines()
        .filter_map(|l| match l {
            Line::Frame(info) => Some(info.pts),
            Line::TimeBase(_) => None,
        })
        .collect();
    match (base, pts) {
        (Some(base), Some(pts)) => Ok(Listed { base, pts }),
        _ => {
            let message = "It does not say when its frames are shown.";
            Err(VideoError::Unreadable(message.into()))
        }
    }
}

/// The first frame, and whether it is said to be HDR.
fn first_frame(path: &Path) -> Result<(FrameInfo, bool), VideoError> {
    let output = reading(path, "info")?
        .args(["-vf", "showinfo=checksum=0", "-frames:v", "1"])
        .args(["-f", "null", "-"])
        .output()?;
    let text = String::from_utf8_lossy(&output.stderr);
    let first = text
        .lines()
        .find_map(|l| match parse(l)? {
            Line::Frame(info) => Some(info),
            Line::TimeBase(_) => None,
        })
        .ok_or_else(|| VideoError::Unreadable(last_line(&text)))?;
    Ok((first, text.lines().any(says_hdr)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_packets_are_not_frames() {
        let shown = "0,      29696,      29696,      512,      151, 0x015c4b56, F=0x0";
        assert_eq!(packet(shown), Some(29696));
        assert_eq!(packet("0, 0, 7, 1, 1542, 0x50cbab85"), Some(7));
        let hidden = "0,      -4608,      -4608,      512,     1822, 0xc3972c67, F=0x5";
        assert_eq!(packet(hidden), None);
    }
}
