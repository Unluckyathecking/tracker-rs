//! Pictures and their exact times.

use super::log::{FrameInfo, Line, Ratio, parse};
use super::{VideoError, program};
use crate::image::Yuv;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout};
use std::sync::mpsc::{Receiver, channel, sync_channel};
use std::thread;

/// Pictures decoded ahead of the reader.
const AHEAD: usize = 4;

/// A video file and the times of its frames.
#[derive(Clone, Debug, PartialEq)]
pub struct Video {
    pub path: PathBuf,
    /// Size as shown, after any rotation, with square pixels.
    pub width: usize,
    pub height: usize,
    time_base: Ratio,
    /// Presentation times in units of the time base, in order.
    pts: Vec<i64>,
    /// Whether pixels in the file are not square.
    stretched: bool,
}

/// What to turn each picture into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// Full-size YUV 4:2:0, for tracking.
    Yuv,
    /// RGBA no wider than this, for showing.
    Rgba { max_width: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub index: usize,
    /// Seconds since the first frame.
    pub time: f64,
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Frame {
    /// For frames asked for as [`Picture::Yuv`].
    pub fn into_yuv(self) -> Option<Yuv> {
        Yuv::new(self.width, self.height, self.data)
    }
}

impl Video {
    /// Read the frame times, without decoding, and the first picture's shape.
    pub fn open(path: &Path) -> Result<Self, VideoError> {
        if !path.is_file() {
            return Err(VideoError::NoFile(path.display().to_string()));
        }
        let (time_base, mut pts) = packet_times(path)?;
        let first = first_frame(path)?;
        if pts.is_empty() {
            return Err(VideoError::Unreadable("It holds no frames.".into()));
        }
        pts.sort_unstable();
        pts.dedup();
        let (width, height) = shown_size(&first)?;
        Ok(Self {
            path: path.to_owned(),
            width,
            height,
            time_base,
            pts,
            stretched: width != first.width,
        })
    }

    pub fn frame_count(&self) -> usize {
        self.pts.len()
    }

    /// Seconds from the first frame to frame `index`, or to the last one.
    pub fn time(&self, index: usize) -> f64 {
        let i = index.min(self.pts.len() - 1);
        (self.pts[i] - self.pts[0]) as f64 * self.time_base.value()
    }

    /// Mean frames a second.
    pub fn rate(&self) -> f64 {
        let last = self.pts.len() - 1;
        if last == 0 {
            0.0
        } else {
            last as f64 / self.time(last)
        }
    }

    /// Decode from frame `start` to the end of the file.
    pub fn frames(&self, start: usize, picture: Picture) -> Result<Frames, VideoError> {
        Frames::start(self, start.min(self.pts.len() - 1), picture)
    }
}

/// The largest picture worth believing: twice 8K each way, and 64 million pixels.
const MAX_SIDE: usize = 16_384;
const MAX_PIXELS: usize = 1 << 26;

/// Real pixels are at most about twice as wide as high, or the reverse.
const PIXEL_SHAPES: std::ops::RangeInclusive<f64> = 0.25..=4.0;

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

/// Copy the packets to a text listing of their times.
fn packet_times(path: &Path) -> Result<(Ratio, Vec<i64>), VideoError> {
    let mut command = program::command()?;
    command.args(["-loglevel", "error", "-copyts"]);
    program::read_from(&mut command, path)?;
    let output = command
        .args(["-map", "0:v:0", "-c", "copy", "-f", "framecrc", "-"])
        .output()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let base = text
        .lines()
        .find_map(|l| Ratio::parse(l.strip_prefix("#tb 0:")?, '/'));
    let Some(base) = base else {
        let reason = String::from_utf8_lossy(&output.stderr);
        return Err(VideoError::Unreadable(last_line(&reason)));
    };
    let pts = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split(',').nth(2)?.trim().parse().ok())
        .collect();
    Ok((base, pts))
}

fn last_line(text: &str) -> String {
    text.lines().last().unwrap_or_default().trim().to_owned()
}

fn first_frame(path: &Path) -> Result<FrameInfo, VideoError> {
    let mut command = program::command()?;
    command.args(["-loglevel", "info"]);
    program::read_from(&mut command, path)?;
    let output = command
        .args(["-map", "0:v:0", "-vf", "showinfo=checksum=0"])
        .args(["-frames:v", "1", "-f", "null", "-"])
        .output()?;
    let text = String::from_utf8_lossy(&output.stderr);
    text.lines()
        .find_map(|l| match parse(l)? {
            Line::Frame(info) => Some(info),
            Line::TimeBase(_) => None,
        })
        .ok_or_else(|| VideoError::Unreadable(last_line(&text)))
}

/// Pictures in order. Stops ffmpeg when dropped.
pub struct Frames {
    child: Child,
    pictures: Receiver<Result<Frame, VideoError>>,
}

impl Frames {
    fn start(video: &Video, start: usize, picture: Picture) -> Result<Self, VideoError> {
        let (width, height) = picture.size(video);
        let bytes = picture
            .bytes(width, height)
            .ok_or_else(|| VideoError::Unreadable("Its pictures are too large.".into()))?;
        let mut command = program::command()?;
        command.args(["-loglevel", "info", "-copyts"]);
        if start > 0 {
            // Aim between this frame and the one before, clear of rounding.
            let between = (video.pts[start - 1] + video.pts[start]) as f64 / 2.0;
            let seconds = between * video.time_base.value();
            command.args(["-seek_timestamp", "1", "-ss", &format!("{seconds:.6}")]);
        }
        program::read_from(&mut command, &video.path)?;
        let mut child = command
            .args(["-map", "0:v:0", "-vf", &picture.filters(video)])
            .args(["-fps_mode", "passthrough", "-f", "rawvideo", "-"])
            .spawn()?;
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        let (Some(stdout), Some(stderr)) = (stdout, stderr) else {
            return Err(VideoError::Stopped("Its output could not be read.".into()));
        };
        let (info_in, info_out) = channel();
        thread::spawn(move || read_log(stderr, &info_in));
        let (picture_in, pictures) = sync_channel(AHEAD);
        let reader = Reader {
            stdout,
            info: info_out,
            bytes,
            width,
            height,
            video: video.clone(),
            start,
            base: video.time_base,
            read: 0,
            trouble: VecDeque::new(),
        };
        thread::spawn(move || {
            for frame in reader {
                let failed = frame.is_err();
                if picture_in.send(frame).is_err() || failed {
                    break;
                }
            }
        });
        Ok(Self { child, pictures })
    }
}

impl Iterator for Frames {
    type Item = Result<Frame, VideoError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.pictures.recv().ok()
    }
}

impl Drop for Frames {
    fn drop(&mut self) {
        // It may already have finished, which is fine.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Picture {
    fn size(self, video: &Video) -> (usize, usize) {
        match self {
            Self::Rgba { max_width } if video.width > max_width => {
                let height = video.height * max_width / video.width;
                (max_width.max(1), height.max(1))
            }
            _ => (video.width, video.height),
        }
    }

    fn bytes(self, width: usize, height: usize) -> Option<usize> {
        // RGBA is the larger of the two, so if it fits then so does YUV.
        let rgba = width.checked_mul(height)?.checked_mul(4)?;
        Some(match self {
            Self::Yuv => Yuv::byte_len(width, height),
            Self::Rgba { .. } => rgba,
        })
    }

    fn filters(self, video: &Video) -> String {
        let (width, height) = self.size(video);
        let resize = video.stretched || (width, height) != (video.width, video.height);
        let scale = if resize {
            format!("scale={width}:{height},setsar=1,")
        } else {
            String::new()
        };
        let format = match self {
            Self::Yuv => "yuv420p",
            Self::Rgba { .. } => "rgba",
        };
        format!("{scale}showinfo=checksum=0,format={format}")
    }
}

enum Log {
    Line(Line),
    Trouble(String),
}

fn read_log(stderr: impl Read, out: &std::sync::mpsc::Sender<Log>) {
    let mut reader = BufReader::new(stderr);
    let mut bytes = Vec::new();
    // Keep reading to the end even if nobody listens, or ffmpeg would block.
    while reader.read_until(b'\n', &mut bytes).is_ok_and(|n| n > 0) {
        let line = String::from_utf8_lossy(&bytes);
        if let Some(parsed) = parse(&line) {
            let _ = out.send(Log::Line(parsed));
        } else if !line.starts_with("[Parsed_showinfo") && !line.trim().is_empty() {
            let _ = out.send(Log::Trouble(line.trim().to_owned()));
        }
        bytes.clear();
    }
}

/// Pairs the nth picture with the nth line about a frame.
struct Reader {
    stdout: ChildStdout,
    info: Receiver<Log>,
    bytes: usize,
    width: usize,
    height: usize,
    video: Video,
    start: usize,
    base: Ratio,
    read: usize,
    trouble: VecDeque<String>,
}

impl Reader {
    fn next_info(&mut self) -> Option<FrameInfo> {
        loop {
            match self.info.recv().ok()? {
                Log::Line(Line::Frame(info)) => return Some(info),
                Log::Line(Line::TimeBase(base)) => self.base = base,
                Log::Trouble(line) => {
                    self.trouble.push_back(line);
                    if self.trouble.len() > 3 {
                        self.trouble.pop_front();
                    }
                }
            }
        }
    }

    fn stopped(&self) -> VideoError {
        VideoError::Stopped(self.trouble.iter().cloned().collect::<Vec<_>>().join(" "))
    }

    /// Which frame of the video this is, and when it is shown.
    fn place(&self, info: FrameInfo) -> (usize, f64) {
        let Some(pts) = info.pts else {
            let index = self.start + self.read;
            return (index, self.video.time(index));
        };
        let unit = self.video.time_base.value();
        let known = &self.video.pts;
        let seconds = pts as f64 * self.base.value() - known[0] as f64 * unit;
        let after = known.partition_point(|p| (p - known[0]) as f64 * unit < seconds);
        let (before, after) = (after.saturating_sub(1), after.min(known.len() - 1));
        let away = |i: usize| (self.video.time(i) - seconds).abs();
        (
            if away(before) < away(after) {
                before
            } else {
                after
            },
            seconds,
        )
    }
}

impl Iterator for Reader {
    type Item = Result<Frame, VideoError>;

    fn next(&mut self) -> Option<Self::Item> {
        let mut data = Vec::new();
        if data.try_reserve_exact(self.bytes).is_err() {
            let message = "There is not enough memory for a picture.";
            return Some(Err(VideoError::Stopped(message.into())));
        }
        let got = (&mut self.stdout)
            .take(self.bytes as u64)
            .read_to_end(&mut data);
        let whole = matches!(got, Ok(n) if n == self.bytes);
        if !whole {
            // A clean end has no spare bytes and no unmatched line.
            let clean = matches!(got, Ok(0)) && self.next_info().is_none() && self.read > 0;
            return if clean {
                None
            } else {
                Some(Err(self.stopped()))
            };
        }
        let Some(info) = self.next_info() else {
            return Some(Err(self.stopped()));
        };
        // A later picture of another size would put every byte after it out of step.
        if (info.width, info.height) != (self.width, self.height) {
            let message = "The picture changes size part way through.";
            return Some(Err(VideoError::Stopped(message.into())));
        }
        let (index, time) = self.place(info);
        self.read += 1;
        Some(Ok(Frame {
            index,
            time,
            width: self.width,
            height: self.height,
            data,
        }))
    }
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
        let picture = Picture::Rgba { max_width: 1 };
        assert_eq!(picture.bytes(usize::MAX / 2, 3), None);
    }
}
