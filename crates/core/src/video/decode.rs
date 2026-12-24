//! Pictures in order, each with its number and exact time.

use super::log::{FrameInfo, Line, Ratio, parse};
use super::{Video, VideoError, program};
use crate::image::Yuv;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, ChildStdout};
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

/// Pictures decoded ahead of the reader.
const AHEAD: usize = 4;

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

/// Pictures in order. Stops ffmpeg when dropped.
pub struct Frames {
    process: Process,
    pictures: Receiver<Result<Frame, VideoError>>,
}

impl Frames {
    pub(super) fn start(video: &Video, start: usize, picture: Picture) -> Result<Self, VideoError> {
        let seek = video.seek_point(start);
        let mut reader = Reader::start(video, seek, picture)?;
        let mut first = reader.next();
        // Seeking should land on a whole picture at or before the one wanted. Some
        // files mislead it, and pictures that follow a part one may be damaged.
        // Reading from the beginning always works.
        let usable =
            reader.began_whole && matches!(&first, Some(Ok(frame)) if frame.index <= start);
        if seek.is_some() && !usable {
            reader.process.stop();
            reader = Reader::start(video, None, picture)?;
            first = reader.next();
        }
        let process = reader.process.clone();
        let (sender, pictures) = sync_channel(AHEAD);
        thread::spawn(move || {
            let wanted = |frame: &Result<Frame, _>| !matches!(frame, Ok(f) if f.index < start);
            for frame in first.into_iter().chain(reader).filter(wanted) {
                let failed = frame.is_err();
                if sender.send(frame).is_err() || failed {
                    break;
                }
            }
        });
        Ok(Self { process, pictures })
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
        self.process.stop();
    }
}

/// A running ffmpeg, shared by whoever may need to stop it.
#[derive(Clone)]
struct Process(Arc<Mutex<Child>>);

impl Process {
    fn stop(&self) {
        let mut child = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // It may already have finished, which is fine.
        let _ = child.kill();
        let _ = child.wait();
    }

    /// For use once its output has ended.
    fn succeeded(&self) -> bool {
        let mut child = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        child.wait().is_ok_and(|status| status.success())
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

    fn bytes(self, width: usize, height: usize) -> usize {
        match self {
            Self::Yuv => Yuv::byte_len(width, height),
            Self::Rgba { .. } => 4 * width * height,
        }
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
    /// The last few things ffmpeg said, once it has finished.
    Ended(String),
}

fn read_log(stderr: impl Read, out: &Sender<Log>) {
    const KEPT: usize = 3;
    let mut reader = BufReader::new(stderr);
    let mut bytes = Vec::new();
    let mut said = VecDeque::new();
    // Keep reading to the end even if nobody listens, or ffmpeg would block.
    while reader.read_until(b'\n', &mut bytes).is_ok_and(|n| n > 0) {
        let line = String::from_utf8_lossy(&bytes);
        if let Some(parsed) = parse(&line) {
            let _ = out.send(Log::Line(parsed));
        } else if !line.starts_with("[Parsed_showinfo") && !line.trim().is_empty() {
            said.push_back(line.trim().to_owned());
            if said.len() > KEPT {
                said.pop_front();
            }
        }
        bytes.clear();
    }
    let _ = out.send(Log::Ended(Vec::from(said).join(" ")));
}

/// Pairs the nth picture with the nth line about a frame.
struct Reader {
    process: Process,
    stdout: ChildStdout,
    log: Receiver<Log>,
    said: String,
    video: Video,
    base: Option<Ratio>,
    width: usize,
    height: usize,
    bytes: usize,
    read_any: bool,
    began_whole: bool,
}

impl Reader {
    fn start(video: &Video, seek: Option<f64>, picture: Picture) -> Result<Self, VideoError> {
        let (width, height) = picture.size(video);
        let mut command = program::command()?;
        command.args(["-loglevel", "info", "-copyts"]);
        if let Some(seconds) = seek {
            // ffmpeg's own trimming after a seek is wrong for files that do not
            // start at zero or whose clock is coarse, so take every picture.
            command.args(["-noaccurate_seek", "-seek_timestamp", "1"]);
            command.args(["-ss", &format!("{seconds:.6}")]);
        }
        program::read_from(&mut command, &video.path)?;
        program::every_frame_once(&mut command);
        let mut child = command
            .args(["-map", "0:v:0", "-vf", &picture.filters(video)])
            .args(["-f", "rawvideo", "-"])
            .spawn()?;
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        let process = Process(Arc::new(Mutex::new(child)));
        let (Some(stdout), Some(stderr)) = (stdout, stderr) else {
            process.stop();
            return Err(VideoError::Stopped("Its output could not be read.".into()));
        };
        let (sender, log) = channel();
        thread::spawn(move || read_log(stderr, &sender));
        Ok(Self {
            process,
            stdout,
            log,
            said: String::new(),
            video: video.clone(),
            base: None,
            width,
            height,
            bytes: picture.bytes(width, height),
            read_any: false,
            began_whole: false,
        })
    }

    fn next_info(&mut self) -> Option<FrameInfo> {
        loop {
            match self.log.recv().ok()? {
                Log::Line(Line::Frame(info)) => return Some(info),
                Log::Line(Line::TimeBase(base)) => self.base = Some(base),
                Log::Ended(said) => self.said = said,
            }
        }
    }

    /// Stop, and say why in ffmpeg's words.
    fn stopped(&mut self) -> VideoError {
        self.process.stop();
        while self.next_info().is_some() {}
        VideoError::Stopped(self.said.clone())
    }

    /// After the last picture. A clean end leaves no line without a picture.
    fn finish(&mut self) -> Option<Result<Frame, VideoError>> {
        let clean = self.next_info().is_none() && self.read_any && self.process.succeeded();
        if clean {
            None
        } else {
            Some(Err(self.stopped()))
        }
    }

    fn frame(&mut self, data: Vec<u8>) -> Result<Frame, VideoError> {
        let Some(info) = self.next_info() else {
            return Err(self.stopped());
        };
        // A later picture of another size would put every byte after it out of step.
        if (info.width, info.height) != (self.width, self.height) {
            let message = "The picture changes size part way through.";
            return Err(VideoError::Stopped(message.into()));
        }
        let (Some(pts), Some(base)) = (info.pts, self.base) else {
            let message = "A frame does not say when it is shown.";
            return Err(VideoError::Stopped(message.into()));
        };
        let (index, time) = self.video.place(pts as f64 * base.value());
        self.began_whole |= !self.read_any && info.whole;
        self.read_any = true;
        Ok(Frame {
            index,
            time,
            width: self.width,
            height: self.height,
            data,
        })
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
        match got {
            Ok(n) if n == self.bytes => Some(self.frame(data)),
            Ok(0) => self.finish(),
            _ => Some(Err(self.stopped())),
        }
    }
}
