//! Opening a file with ffmpeg: its size and the time of every frame.

use super::decode::Ffmpeg;
use super::log::{FrameInfo, Line, parse, ratio, says_full_range};
use super::{Ratio, Times, Video, VideoError, program, shown_size};
use std::collections::HashSet;
use std::io::{self, BufReader, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;

impl Video {
    /// Read the frame times, without decoding where possible, and the shape of
    /// the first picture.
    pub fn open(path: &Path) -> Result<Self, VideoError> {
        if !path.is_file() {
            return Err(VideoError::NoFile(path.display().to_string()));
        }
        let First {
            info,
            time,
            full_range,
        } = first_frame(path)?;
        let size = shown_size(info.width, info.height, info.pixel_shape)?;
        // Times the file does not state are worked out by decoding from the start,
        // and decoding from anywhere else could give others.
        let (listed, stated) = match stated_times(path, time)? {
            Some(listed) => (listed, true),
            None => (decoded_times(path)?, false),
        };
        let times = Times::new(listed.base, listed.pts)
            .ok_or_else(|| VideoError::Unreadable("It holds no frames.".into()))?;
        let source = Ffmpeg {
            stretched: size.0 != info.width,
            full_range,
            can_seek: stated,
        };
        Ok(Self::new(path.to_owned(), size, times, Arc::new(source)))
    }
}

/// Times as the file lists them, in any order.
struct Listed {
    base: Ratio,
    pts: Vec<i64>,
}

impl Listed {
    /// Without those shown before both the picture stored first and the first that can
    /// be decoded, whose time in seconds is given. A clip cut from a longer one may begin
    /// with some that need pictures left behind. A damaged start is not left out.
    fn starting(self, stored_first: i64, decoded: Option<f64>) -> Self {
        let tick = self.base.value();
        let decoded = decoded.unwrap_or(f64::NEG_INFINITY);
        let earliest = decoded.min(stored_first as f64 * tick) - tick / 2.0;
        let shown = self.pts.into_iter().filter(|p| *p as f64 * tick > earliest);
        Self {
            base: self.base,
            pts: shown.collect(),
        }
    }
}

/// What decoding one frame shows.
struct First {
    info: FrameInfo,
    /// The file's own time of it, in seconds.
    time: Option<f64>,
    /// Whether brightness runs from 0 to 255.
    full_range: bool,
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
/// as in AVI files that store frames out of order, or if two are the same. `decoded` is
/// when the first picture that can be decoded is shown.
fn stated_times(path: &Path, decoded: Option<f64>) -> Result<Option<Listed>, VideoError> {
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
    let packets: Vec<Packet> = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(packet)
        .collect();
    let shown = if text.lines().any(|l| l == "#codec_id 0: vp8") {
        shown_in_vp8(path, &packets)?
    } else {
        vec![true; packets.len()]
    };
    let pts: Option<Vec<i64>> = packets
        .iter()
        .zip(shown)
        .filter(|(packet, shown)| *shown && !packet.cut_off)
        .map(|(packet, _)| (packet.pts != i64::MIN).then_some(packet.pts))
        .collect();
    let distinct = |pts: &Vec<i64>| pts.iter().collect::<HashSet<_>>().len() == pts.len();
    let stored_first = packets.first().map_or(i64::MIN, |packet| packet.pts);
    let listed = pts.filter(distinct).map(|pts| Listed { base, pts });
    Ok(listed.map(|listed| listed.starting(stored_first, decoded)))
}

#[derive(Debug, PartialEq)]
struct Packet {
    pts: i64,
    size: u64,
    /// Only there to help decode others, as the frames cut off a trimmed clip are.
    cut_off: bool,
}

fn packet(line: &str) -> Option<Packet> {
    const HIDDEN: u32 = 4;
    let mut fields = line.split(',').map(str::trim);
    let pts = fields.nth(2)?.parse().ok()?;
    let size = fields.nth(1)?.parse().ok()?;
    let flags = fields
        .find_map(|f| f.strip_prefix("F=0x"))
        .and_then(|f| u32::from_str_radix(f, 16).ok())
        .unwrap_or(0);
    Some(Packet {
        pts,
        size,
        cut_off: flags & HIDDEN != 0,
    })
}

/// Which packets hold a picture to show. VP8 has others, which only help to decode
/// those after them, and nothing says so but a bit in their first byte.
fn shown_in_vp8(path: &Path, packets: &[Packet]) -> Result<Vec<bool>, VideoError> {
    const SHOWN: u8 = 0x10;
    let mut child = reading(path, "quiet")?
        .args(["-c", "copy", "-f", "rawvideo", "-"])
        .stderr(Stdio::null())
        .spawn()?;
    let stdout = child.stdout.take();
    let stdout = stdout.ok_or_else(|| io::Error::from(io::ErrorKind::BrokenPipe))?;
    let mut data = BufReader::new(stdout);
    let shown: io::Result<Vec<bool>> = packets
        .iter()
        .map(|packet| {
            let mut rest = data.by_ref().take(packet.size);
            let first = rest.by_ref().bytes().next().transpose()?;
            io::copy(&mut rest, &mut io::sink())?;
            // An empty packet repeats the picture before it.
            Ok(first.is_none_or(|byte| byte & SHOWN != 0))
        })
        .collect();
    // It cannot be stuck writing once there is nobody to write to.
    drop(data);
    child.wait()?;
    Ok(shown?)
}

/// Times for the frames of an `.mpg` file, no two the same. `None` if that cannot be
/// done.
///
/// Such a file may give a time to only a few of its frames. If a frame begins right
/// at the end of a packet, ffmpeg gives it the time meant for the next one. It counts
/// on from there, one frame late, until the next time given, which two frames then
/// share. Such frames are really evenly spaced.
fn spaced_evenly(pts: &[i64]) -> Option<Vec<i64>> {
    let steps: Vec<f64> = pts.windows(2).map(|p| p[1] as f64 - p[0] as f64).collect();
    let mut sorted = steps.clone();
    sorted.sort_unstable_by(f64::total_cmp);
    let usual = sorted[sorted.len() / 2];
    // A gap counts as two steps and a repeat as none.
    let count: f64 = steps.iter().map(|step| (step / usual).round()).sum();
    let step = steps.iter().sum::<f64>() / count;
    let first = *pts.first()? as f64;
    let even: Vec<f64> = (0..pts.len()).map(|n| first + n as f64 * step).collect();
    let near = |(even, pts): (&f64, &i64)| (even - *pts as f64).abs() < 1.5 * step;
    even.iter()
        .zip(pts)
        .all(near)
        .then(|| even.iter().map(|time| time.round() as i64).collect())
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
    let refused = |message: &str| VideoError::Unreadable(message.into());
    let (Some(base), Some(pts)) = (base, pts) else {
        return Err(refused("It does not say when its frames are shown."));
    };
    let pts = if pts.is_sorted_by(|a, b| a < b) {
        Some(pts)
    } else if format(&text) == Some("mpeg") {
        spaced_evenly(&pts)
    } else {
        // A repeat may come with a picture that was dropped, so no times are safe.
        None
    };
    let pts = pts.ok_or_else(|| {
        refused(
            "The times of its pictures repeat or go backwards, so any speed measured \
             from it would be wrong. Use the original file from the camera, or save \
             it as an MP4 from the program that made it.",
        )
    })?;
    Ok(Listed { base, pts })
}

/// ffmpeg's name for the kind of file it read. It is `mpeg` for an `.mpg`, but
/// `mpegts` for the streams that some cameras record.
fn format(log: &str) -> Option<&str> {
    let input = log.lines().find_map(|l| l.strip_prefix("Input #0, "))?;
    Some(input.split_once(", from ")?.0)
}

fn first_frame(path: &Path) -> Result<First, VideoError> {
    let output = reading(path, "info")?
        .args(["-vf", "showinfo=checksum=0", "-frames:v", "1"])
        .args(["-f", "null", "-"])
        .output()?;
    let text = String::from_utf8_lossy(&output.stderr);
    let (mut base, mut first) = (None, None);
    for line in text.lines().filter_map(parse) {
        match line {
            Line::TimeBase(ratio) => base = Some(ratio),
            Line::Frame(info) => first = first.or(Some(info)),
        }
    }
    let info = first.ok_or_else(|| VideoError::Unreadable(last_line(&text)))?;
    Ok(First {
        info,
        time: info
            .pts
            .zip(base)
            .map(|(pts, base)| pts as f64 * base.value()),
        full_range: text.lines().any(says_full_range),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_packets_are_not_frames() {
        let shown = "0,      29696,      29696,      512,      151, 0x015c4b56, F=0x0";
        let expected = |pts, size, cut_off| Some(Packet { pts, size, cut_off });
        assert_eq!(packet(shown), expected(29696, 151, false));
        let short = "0, 0, 7, 1, 1542, 0x50cbab85";
        assert_eq!(packet(short), expected(7, 1542, false));
        let hidden = "0,      -4608,      -4608,      512,     1822, 0xc3972c67, F=0x5";
        assert_eq!(packet(hidden), expected(-4608, 1822, true));
    }

    #[test]
    fn the_kind_of_file_is_read_from_the_log() {
        let log = "[mpeg @ 0x5] odd\nInput #0, mpeg, from 'a, from b.mpg':\n  Duration";
        assert_eq!(format(log), Some("mpeg"));
        assert_eq!(format("Input #0, mpegts, from 'mpeg':"), Some("mpegts"));
        assert_eq!(
            format("Input #0, matroska,webm, from 'a':"),
            Some("matroska,webm")
        );
        assert_eq!(format("nothing"), None);
    }

    #[test]
    fn frames_that_share_a_time_are_spaced_evenly_or_refused() {
        // The third and fourth are one late, up to a time shared by two. At 23.976 a
        // second frames are 3753.75 ticks apart.
        let late = vec![100, 3854, 11361, 15115, 15115, 18869, 22623];
        for (n, time) in spaced_evenly(&late).unwrap().into_iter().enumerate() {
            let really = 100.0 + 3753.75 * n as f64;
            assert!((time as f64 - really).abs() <= 1.0, "{n} at {time}");
        }
        // Two recordings joined, each with its own clock, and no clock at all.
        assert_eq!(spaced_evenly(&[0, 10, 20, 30, 0, 10, 20, 30]), None);
        assert_eq!(spaced_evenly(&[5, 5, 5]), None);
    }
}
