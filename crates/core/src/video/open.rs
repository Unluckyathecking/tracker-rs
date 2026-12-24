//! Opening a file with ffmpeg: its size and the time of every frame.

use super::decode::Ffmpeg;
use super::log::{FrameInfo, Line, parse, ratio, says_full_range};
use super::run::{Output, Pipe, Running, Stop, everything};
use super::{Ratio, Times, Video, VideoError, program, shown_size};
use std::collections::HashSet;
use std::io::{self, BufReader, Read};
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

impl Video {
    /// Read the frame times, without decoding where possible, and the shape of
    /// the first picture.
    pub fn open(path: &Path) -> Result<Self, VideoError> {
        Self::open_until(path, &Stop::default())
    }

    /// As [`open`](Self::open), but another thread may stop it. By the time this
    /// returns ffmpeg has gone, unless it is stuck and could not be stopped.
    pub fn open_until(path: &Path, stop: &Stop) -> Result<Self, VideoError> {
        let file = path.to_owned();
        if !stop.unless_stopped(move || file.is_file())? {
            return Err(VideoError::NoFile(path.display().to_string()));
        }
        let First {
            info,
            time,
            full_range,
        } = first_frame(path, stop)?;
        let size = shown_size(info.width, info.height, info.pixel_shape)?;
        // Times the file does not state are worked out by decoding from the start,
        // and decoding from anywhere else could give others.
        let (listed, stated) = match stated_times(path, time, stop)? {
            Some(listed) => (listed, true),
            None => (decoded_times(path, stop)?, false),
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

fn run(command: &mut Command, stop: &Stop) -> Result<Output<Vec<u8>>, VideoError> {
    Running::start(command, stop, everything)?.finish()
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
fn stated_times(
    path: &Path,
    decoded: Option<f64>,
    stop: &Stop,
) -> Result<Option<Listed>, VideoError> {
    let mut command = reading(path, "error")?;
    let output = run(command.args(["-c", "copy", "-f", "framecrc", "-"]), stop)?;
    let text = String::from_utf8_lossy(&output.stdout);
    let base = text
        .lines()
        .find_map(|l| ratio(l.strip_prefix("#tb 0:")?, '/'));
    let Some(base) = base else {
        return Err(VideoError::Unreadable(last_line(&output.stderr)));
    };
    let packets: Vec<Packet> = text
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(packet)
        .collect();
    let shown = if text.lines().any(|l| l == "#codec_id 0: vp8") {
        shown_in_vp8(path, &packets, stop)?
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
/// those after them, and nothing says so but a bit in their first byte. Those are
/// never whole pictures. One that claims to be is damaged, as all zeros would be.
fn shown_in_vp8(path: &Path, packets: &[Packet], stop: &Stop) -> Result<Vec<bool>, VideoError> {
    let sizes: Vec<u64> = packets.iter().map(|packet| packet.size).collect();
    let mut command = reading(path, "quiet")?;
    command.args(["-c", "copy", "-f", "rawvideo", "-"]);
    let read = move |pipe| shown(BufReader::new(pipe), &sizes);
    Ok(Running::start(&mut command, stop, read)?.finish()?.stdout)
}

fn shown(mut data: BufReader<Pipe>, sizes: &[u64]) -> io::Result<Vec<bool>> {
    const SHOWN: u8 = 0x10;
    const NOT_WHOLE: u8 = 0x01;
    let packet = |size: &u64| {
        let mut rest = data.by_ref().take(*size);
        let first = rest.by_ref().bytes().next().transpose()?;
        io::copy(&mut rest, &mut io::sink())?;
        // An empty packet repeats the picture before it.
        Ok(first.is_none_or(|byte| byte & (SHOWN | NOT_WHOLE) != NOT_WHOLE))
    };
    sizes.iter().map(packet).collect()
}

/// What `.mpg` files do between one frame and the next.
#[derive(Clone, Copy, PartialEq)]
enum Step {
    Repeat,
    One,
    /// Film shown on television holds every other frame for half as long again.
    OneAndAHalf,
    Two,
}

/// The steps between the frames of an `.mpg` file. `None` if there are any others.
fn steps(pts: &[i64]) -> Option<Vec<Step>> {
    let steps: Vec<f64> = pts.windows(2).map(|p| p[1] as f64 - p[0] as f64).collect();
    let mut sorted = steps.clone();
    sorted.sort_unstable_by(f64::total_cmp);
    // Half of the steps in a film are longer than one.
    let one = sorted.get(sorted.len() / 4).copied().unwrap_or(1.0);
    if one <= 0.0 {
        return None;
    }
    let near = |step: f64, size: f64| (step / one - size).abs() < 0.25;
    let name = |step: f64| match step {
        s if near(s, 0.0) => Some(Step::Repeat),
        s if near(s, 1.0) => Some(Step::One),
        s if near(s, 1.5) => Some(Step::OneAndAHalf),
        s if near(s, 2.0) => Some(Step::Two),
        _ => None,
    };
    steps.into_iter().map(name).collect()
}

/// Times for the frames of an `.mpg` file, no two the same. `None` if a picture may
/// be missing.
///
/// Such a file may give a time to only a few of its frames. If a frame begins right
/// at the end of a packet, ffmpeg gives it the time meant for the next one. It counts
/// on from there, one frame late, until the next time given, which two frames then
/// share. Such frames are really evenly spaced.
///
/// So each gap is of two steps, and a repeat closes it before the next begins. After
/// any other gap the times may be late, or a picture may have been dropped.
fn times_in_mpg(pts: Vec<i64>) -> Option<Vec<i64>> {
    let steps = steps(&pts)?;
    let as_given = |step: &Step| matches!(step, Step::One | Step::OneAndAHalf);
    if steps.iter().all(as_given) {
        return Some(pts);
    }
    let mut is_late = false;
    for step in &steps {
        is_late = match (step, is_late) {
            (Step::One, _) => is_late,
            (Step::Two, false) => true,
            (Step::Repeat, true) => false,
            _ => return None,
        };
    }
    if is_late {
        return None;
    }
    let first = *pts.first()? as f64;
    let step = (*pts.last()? as f64 - first) / steps.len() as f64;
    let even = |n| (first + n as f64 * step).round() as i64;
    Some((0..pts.len()).map(even).collect())
}

/// Decode everything and note when each frame is shown.
fn decoded_times(path: &Path, stop: &Stop) -> Result<Listed, VideoError> {
    let mut command = reading(path, "info")?;
    program::every_frame_once(&mut command, stop)?;
    // It writes a little for each frame, which is not used. But if a launcher started
    // ffmpeg, it is having nowhere to write that ends it.
    command
        .args(["-vf", "showinfo=checksum=0", "-c:v", "wrapped_avframe"])
        .args(["-flush_packets", "1", "-f", "rawvideo", "-"]);
    let ignore = |mut pipe: Pipe| io::copy(&mut pipe, &mut io::sink());
    let text = Running::start(&mut command, stop, ignore)?.finish()?.stderr;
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
    let pts = if format(&text) == Some("mpeg") {
        times_in_mpg(pts)
    } else {
        // A repeat may come with a picture that was dropped, so no times are safe.
        Some(pts).filter(|pts| pts.is_sorted_by(|a, b| a < b))
    };
    let pts = pts.ok_or_else(|| {
        refused(
            "The times of its pictures repeat, go backwards or leave a gap, so speeds \
             measured from it could be wrong. Use the original file from the camera, \
             or save it as an MP4 from the program that made it. Converting this file \
             would keep the wrong times.",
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

fn first_frame(path: &Path, stop: &Stop) -> Result<First, VideoError> {
    let mut command = reading(path, "info")?;
    command
        .args(["-vf", "showinfo=checksum=0", "-frames:v", "1"])
        .args(["-f", "null", "-"]);
    let text = run(&mut command, stop)?.stderr;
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
    fn times_one_late_are_spaced_evenly() {
        // The third and fourth are one late, up to a time shared by two. At 23.976 a
        // second frames are 3753.75 ticks apart.
        let late = vec![100, 3854, 11361, 15115, 15115, 18869, 22623];
        for (n, time) in times_in_mpg(late).unwrap().into_iter().enumerate() {
            let really = 100.0 + 3753.75 * n as f64;
            assert!((time as f64 - really).abs() <= 1.0, "{n} at {time}");
        }
        // Twice over, and a gap closed at once.
        let twice = vec![0, 1, 3, 4, 4, 5, 7, 7, 8];
        assert_eq!(times_in_mpg(twice), Some((0..9).collect()));
    }

    #[test]
    fn times_of_film_and_of_one_frame_are_kept() {
        // Frames last 3003 and 4504.5 ticks in turn.
        let film = vec![0, 3003, 7508, 10511, 15015, 18018, 22523, 25526, 30030];
        assert_eq!(times_in_mpg(film.clone()), Some(film));
        assert_eq!(times_in_mpg(vec![7]), Some(vec![7]));
    }

    #[test]
    fn times_that_may_hide_a_missing_picture_are_refused() {
        let cases: [&[i64]; 9] = [
            // After a gap that is closed, one where the ninth was dropped.
            &[0, 1, 2, 4, 5, 5, 6, 7, 9, 10, 11, 12],
            // A gap still open at the end, with a repeat before it and without, and
            // at the start of another.
            &[0, 1, 2, 3, 5, 5, 6, 7, 8, 10, 11],
            &[0, 1, 2, 3, 5, 6, 7, 8],
            &[0, 1, 2, 3, 5, 6, 8, 8, 8, 9, 10, 11, 12],
            // A repeat with no gap before it, and one too many.
            &[0, 1, 2, 2, 3, 5, 6, 7],
            &[0, 1, 3, 3, 3, 4, 5, 6, 7, 8, 9],
            // A longer gap, even with enough repeats after it.
            &[0, 1, 2, 5, 5, 5, 6, 7, 8, 9, 10],
            // Two recordings joined, each with its own clock, and no clock at all.
            &[0, 10, 20, 30, 0, 10, 20, 30],
            &[5, 5, 5],
        ];
        for times in cases {
            assert_eq!(times_in_mpg(times.to_vec()), None, "{times:?}");
        }
        // Film, with a picture dropped.
        let film = vec![0, 2, 5, 7, 10, 12, 17, 20, 22, 25];
        assert_eq!(times_in_mpg(film), None);
    }
}
