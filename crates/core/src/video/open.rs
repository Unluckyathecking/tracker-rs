//! What a video file holds: its size and the time of every frame.

use super::decode::{Frames, Picture};
use super::log::{FrameInfo, Line, Ratio, parse};
use super::{VideoError, program};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The largest picture worth believing: twice 8K each way, and 64 million pixels.
const MAX_SIDE: usize = 16_384;
const MAX_PIXELS: usize = program::MAX_PIXELS;

/// Real pixels are at most about twice as wide as high, or the reverse.
const PIXEL_SHAPES: std::ops::RangeInclusive<f64> = 0.25..=4.0;

/// A video file and the times of its frames.
#[derive(Clone, Debug, PartialEq)]
pub struct Video {
    pub path: PathBuf,
    /// Size as shown, after any rotation, with square pixels.
    pub width: usize,
    pub height: usize,
    /// Whether pixels in the file are not square.
    pub(super) stretched: bool,
    times: Times,
}

/// Presentation times in units of the time base, in order.
#[derive(Clone, Debug, PartialEq)]
struct Times {
    base: Ratio,
    pts: Vec<i64>,
    /// Whether the file states them all. If not they were worked out by decoding
    /// from the start, and decoding from anywhere else could give others.
    stated: bool,
}

impl Video {
    /// Read the frame times, without decoding where possible, and the shape of
    /// the first picture.
    pub fn open(path: &Path) -> Result<Self, VideoError> {
        if !path.is_file() {
            return Err(VideoError::NoFile(path.display().to_string()));
        }
        let first = first_frame(path)?;
        let (width, height) = shown_size(&first)?;
        let times = match stated_times(path)? {
            Some(times) => times,
            None => decoded_times(path)?,
        };
        if times.pts.is_empty() {
            return Err(VideoError::Unreadable("It holds no frames.".into()));
        }
        Ok(Self {
            path: path.to_owned(),
            width,
            height,
            stretched: width != first.width,
            times,
        })
    }

    pub fn frame_count(&self) -> usize {
        self.times.pts.len()
    }

    /// Seconds from the first frame to frame `index`, or to the last one.
    pub fn time(&self, index: usize) -> f64 {
        let i = index.min(self.frame_count() - 1);
        self.stamp(i) - self.stamp(0)
    }

    /// Mean frames a second.
    pub fn rate(&self) -> f64 {
        let last = self.frame_count() - 1;
        if last == 0 {
            0.0
        } else {
            last as f64 / self.time(last)
        }
    }

    /// Decode from frame `start` to the end of the file.
    pub fn frames(&self, start: usize, picture: Picture) -> Result<Frames, VideoError> {
        Frames::start(self, start.min(self.frame_count() - 1), picture)
    }

    /// The file's own time of a frame, in seconds.
    fn stamp(&self, index: usize) -> f64 {
        self.times.pts[index] as f64 * self.times.base.value()
    }

    /// Where to ask ffmpeg to start for this frame. `None` is the beginning.
    pub(super) fn seek_point(&self, index: usize) -> Option<f64> {
        (index > 0 && self.times.stated).then(|| self.stamp(index))
    }

    /// Which frame is shown at one of the file's own times, and the seconds since
    /// the first frame.
    pub(super) fn place(&self, stamp: f64) -> (usize, f64) {
        let after = self
            .times
            .pts
            .partition_point(|p| (*p as f64 * self.times.base.value()) < stamp);
        let (before, after) = (after.saturating_sub(1), after.min(self.frame_count() - 1));
        let away = |i: usize| (self.stamp(i) - stamp).abs();
        let nearest = if away(before) < away(after) {
            before
        } else {
            after
        };
        (nearest, stamp - self.stamp(0))
    }
}

/// Size with square pixels. The numbers come from the file, so check them before
/// anything is allocated.
fn shown_size(first: &FrameInfo) -> Result<(usize, usize), VideoError> {
    let shape = first.pixel_shape.map_or(1.0, Ratio::value);
    if !PIXEL_SHAPES.contains(&shape) {
        let message = "It claims an impossible pixel shape.";
        return Err(VideoError::Unreadable(message.into()));
    }
    let side = 1..=MAX_SIDE;
    let sound = |w: usize, h: usize| side.contains(&w) && side.contains(&h) && w * h <= MAX_PIXELS;
    let height = first.height;
    if sound(first.width, height) {
        let width = (first.width as f64 * shape).round() as usize;
        if sound(width, height) {
            return Ok((width, height));
        }
    }
    let message = format!("Its pictures are too large ({} x {height}).", first.width);
    Err(VideoError::Unreadable(message))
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
fn stated_times(path: &Path) -> Result<Option<Times>, VideoError> {
    let output = reading(path, "error")?
        .args(["-c", "copy", "-f", "framecrc", "-"])
        .output()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let base = text
        .lines()
        .find_map(|l| Ratio::parse(l.strip_prefix("#tb 0:")?, '/'));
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
    Ok(pts.map(|pts| Times {
        base,
        pts: in_order(pts),
        stated: true,
    }))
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
fn decoded_times(path: &Path) -> Result<Times, VideoError> {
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
        (Some(base), Some(pts)) => Ok(Times {
            base,
            pts: in_order(pts),
            stated: false,
        }),
        _ => {
            let message = "It does not say when its frames are shown.";
            Err(VideoError::Unreadable(message.into()))
        }
    }
}

fn in_order(mut pts: Vec<i64>) -> Vec<i64> {
    pts.sort_unstable();
    pts.dedup();
    pts
}

fn first_frame(path: &Path) -> Result<FrameInfo, VideoError> {
    let output = reading(path, "info")?
        .args(["-vf", "showinfo=checksum=0", "-frames:v", "1"])
        .args(["-f", "null", "-"])
        .output()?;
    let text = String::from_utf8_lossy(&output.stderr);
    text.lines()
        .find_map(|l| match parse(l)? {
            Line::Frame(info) => Some(info),
            Line::TimeBase(_) => None,
        })
        .ok_or_else(|| VideoError::Unreadable(last_line(&text)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_from_a_file_are_checked_before_use() {
        let size = |width, height, top, bottom| {
            shown_size(&FrameInfo {
                pts: None,
                width,
                height,
                whole: true,
                pixel_shape: Some(Ratio { top, bottom }),
            })
            .ok()
        };
        assert_eq!(size(720, 576, 16, 15), Some((768, 576)));
        assert_eq!(size(7680, 4320, 1, 1), Some((7680, 4320)));
        // Too wide, too wide once stretched, too many pixels, empty, absurd shapes.
        assert_eq!(size(20_000, 10, 1, 1), None);
        assert_eq!(size(10_000, 10, 2, 1), None);
        assert_eq!(size(16_000, 16_000, 1, 1), None);
        assert_eq!(size(0, 10, 1, 1), None);
        assert_eq!(size(usize::MAX, usize::MAX, 1, 1), None);
        assert_eq!(size(64, 48, i64::MAX, 1), None);
        assert_eq!(size(64, 48, 1, 9), None);
    }

    #[test]
    fn hidden_packets_are_not_frames() {
        let shown = "0,      29696,      29696,      512,      151, 0x015c4b56, F=0x0";
        assert_eq!(packet(shown), Some(29696));
        assert_eq!(packet("0, 0, 7, 1, 1542, 0x50cbab85"), Some(7));
        let hidden = "0,      -4608,      -4608,      512,     1822, 0xc3972c67, F=0x5";
        assert_eq!(packet(hidden), None);
    }
}
