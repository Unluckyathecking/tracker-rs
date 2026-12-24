//! Opening a file with ffmpeg: its size and the time of every frame.

use super::decode::Ffmpeg;
use super::log::{FrameInfo, Line, parse, ratio};
use super::{Ratio, Times, Video, VideoError, program, shown_size};
use std::collections::HashSet;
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
        let first = first_frame(path)?;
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
        Ok(Self::new(path.to_owned(), size, times, Arc::new(source)))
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
/// as in AVI files that store frames out of order, or if two are the same.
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
    let distinct = |pts: &Vec<i64>| pts.iter().collect::<HashSet<_>>().len() == pts.len();
    Ok(pts.filter(distinct).map(|pts| Listed { base, pts }))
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

/// Times of decoded frames, no two the same. `None` if that cannot be done.
///
/// An MPEG file may give a time to only a few of its frames. If a frame begins right
/// at the end of a packet, ffmpeg gives it the time meant for the next one. It counts
/// on from there, one frame late, until the next time given, which two frames then
/// share. Such frames are really evenly spaced.
fn one_time_each(pts: Vec<i64>) -> Option<Vec<i64>> {
    let steps: Vec<f64> = pts.windows(2).map(|p| p[1] as f64 - p[0] as f64).collect();
    if steps.iter().all(|step| *step > 0.0) {
        return Some(pts);
    }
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
        .zip(&pts)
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
    let pts = one_time_each(pts)
        .ok_or_else(|| refused("The times it gives its pictures repeat or go backwards."))?;
    Ok(Listed { base, pts })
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
    fn hidden_packets_are_not_frames() {
        let shown = "0,      29696,      29696,      512,      151, 0x015c4b56, F=0x0";
        assert_eq!(packet(shown), Some(29696));
        assert_eq!(packet("0, 0, 7, 1, 1542, 0x50cbab85"), Some(7));
        let hidden = "0,      -4608,      -4608,      512,     1822, 0xc3972c67, F=0x5";
        assert_eq!(packet(hidden), None);
    }

    #[test]
    fn frames_that_share_a_time_are_spaced_evenly_or_refused() {
        // Uneven, but nothing is wrong with them.
        let uneven = vec![0, 3, 13, 17];
        assert_eq!(one_time_each(uneven.clone()), Some(uneven));
        assert_eq!(one_time_each(vec![7]), Some(vec![7]));
        // The third and fourth are one late, up to a time shared by two. At 23.976 a
        // second frames are 3753.75 ticks apart.
        let late = vec![100, 3854, 11361, 15115, 15115, 18869, 22623];
        for (n, time) in one_time_each(late).unwrap().into_iter().enumerate() {
            let really = 100.0 + 3753.75 * n as f64;
            assert!((time as f64 - really).abs() <= 1.0, "{n} at {time}");
        }
        // Two recordings joined, each with its own clock, and no clock at all.
        assert_eq!(one_time_each(vec![0, 10, 20, 30, 0, 10, 20, 30]), None);
        assert_eq!(one_time_each(vec![5, 5, 5]), None);
    }
}
