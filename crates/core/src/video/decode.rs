//! Pictures from ffmpeg, read ahead on another thread.

use super::log::{FrameInfo, Line, parse};
use super::run::{PATIENCE, Stop};
use super::{Frame, Frames, Picture, Ratio, Source, Video, VideoError, program};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::process::{Child, ChildStdout};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// Pictures decoded ahead of the reader.
const AHEAD: usize = 4;

/// Decodes a file by running ffmpeg on it.
#[derive(Clone, Copy, Debug)]
pub struct Ffmpeg {
    /// Whether pixels in the file are not square.
    pub stretched: bool,
    /// Whether brightness runs from 0 to 255 instead of 16 to 235.
    pub full_range: bool,
    /// Whether decoding may start part way through.
    pub can_seek: bool,
}

impl Source for Ffmpeg {
    fn frames(&self, video: &Video, start: usize, picture: Picture) -> Result<Frames, VideoError> {
        Ok(Frames::new(Stream::start(*self, video, start, picture)?))
    }
}

/// Pictures in order. Dropping it stops ffmpeg, and returns once the file is free,
/// or after [`PATIENCE`] if ffmpeg is stuck.
struct Stream {
    process: Process,
    /// Here until it is dropped.
    pictures: Option<Receiver<Result<Frame, VideoError>>>,
    /// Carries nothing. The other end goes when the worker has finished.
    finished: Receiver<()>,
}

impl Stream {
    fn start(
        ffmpeg: Ffmpeg,
        video: &Video,
        start: usize,
        picture: Picture,
    ) -> Result<Self, VideoError> {
        // Where to ask ffmpeg to start for this frame. `None` is the beginning.
        let seek = (start > 0 && ffmpeg.can_seek).then(|| video.times().stamp(start));
        let filters = filters(picture, video, ffmpeg);
        let mut reader = Reader::start(video, seek, picture, &filters)?;
        let mut first = reader.next();
        // Seeking should land on a whole picture at or before the one wanted. Some
        // files mislead it, and pictures that follow a part one may be damaged.
        // Reading from the beginning always works.
        let usable =
            reader.began_whole && matches!(&first, Some(Ok(frame)) if frame.index <= start);
        if seek.is_some() && !usable {
            drop(reader);
            reader = Reader::start(video, None, picture, &filters)?;
            first = reader.next();
        }
        let process = reader.process.clone();
        // Times that were worked out belong to the pictures in the order they came.
        let timed = (!ffmpeg.can_seek).then(|| video.clone());
        let place = move |(index, frame): (usize, Result<Frame, _>)| match &timed {
            Some(video) => frame.map(|frame| Frame {
                index,
                time: video.time(index),
                ..frame
            }),
            None => frame,
        };
        let (sender, pictures) = sync_channel(AHEAD);
        let (working, finished) = channel::<()>();
        thread::spawn(move || {
            let wanted = |frame: &Result<Frame, _>| !matches!(frame, Ok(f) if f.index < start);
            let frames = first.into_iter().chain(reader).enumerate().map(place);
            for frame in frames.filter(wanted) {
                let failed = frame.is_err();
                if sender.send(frame).is_err() || failed {
                    break;
                }
            }
            // The reader is gone by now, and has waited for ffmpeg.
            drop(working);
        });
        Ok(Self {
            process,
            pictures: Some(pictures),
            finished,
        })
    }
}

impl Iterator for Stream {
    type Item = Result<Frame, VideoError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.pictures.as_ref()?.recv().ok()
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // The worker may be waiting to hand over a picture, or for ffmpeg.
        drop(self.pictures.take());
        self.process.kill();
        // A read from a pipe cannot be called off, so a stuck worker is left behind.
        let _ = self.finished.recv_timeout(PATIENCE);
    }
}

/// A running ffmpeg, shared by whoever may need to stop it.
#[derive(Clone)]
struct Process(Arc<Mutex<Child>>);

impl Process {
    fn child(&self) -> MutexGuard<'_, Child> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn kill(&self) {
        // It may already have finished, which is fine.
        let _ = self.child().kill();
    }

    /// Wait for it to finish, and say whether it succeeded. `None` if it is still
    /// going at the time given.
    fn wait(&self, until: Option<Instant>) -> Option<bool> {
        const PAUSE: Duration = Duration::from_millis(2);
        loop {
            // Held only for a moment, as someone else may want to stop it.
            let status = self.child().try_wait();
            match status {
                Ok(None) if until.is_some_and(|until| Instant::now() >= until) => return None,
                Ok(None) => thread::sleep(PAUSE),
                Ok(Some(status)) => return Some(status.success()),
                Err(_) => return Some(false),
            }
        }
    }
}

fn filters(picture: Picture, video: &Video, ffmpeg: Ffmpeg) -> String {
    let (width, height) = picture.size(video.width, video.height);
    let resize = ffmpeg.stretched || (width, height) != (video.width, video.height);
    let scale = if ffmpeg.full_range && picture == Picture::Yuv {
        // Whoever measures brightness then has one range to deal with.
        // Older versions of ffmpeg do not pass on which one the file has.
        format!("scale={width}:{height}:in_range=pc:out_range=tv,format=yuv420p,setsar=1,")
    } else if resize {
        format!("scale={width}:{height},setsar=1,")
    } else {
        String::new()
    };
    let format = match picture {
        Picture::Yuv => "yuv420p",
        Picture::Rgba { .. } => "rgba",
    };
    format!("{scale}showinfo=checksum=0,format={format}")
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
    /// `None` once closed.
    stdout: Option<ChildStdout>,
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
    fn start(
        video: &Video,
        seek: Option<f64>,
        picture: Picture,
        filters: &str,
    ) -> Result<Self, VideoError> {
        let (width, height) = picture.size(video.width, video.height);
        let mut command = program::command()?;
        command.args(["-loglevel", "info", "-copyts"]);
        if let Some(seconds) = seek {
            // ffmpeg's own trimming after a seek is wrong for files that do not
            // start at zero or whose clock is coarse, so take every picture.
            command.args(["-noaccurate_seek", "-seek_timestamp", "1"]);
            command.args(["-ss", &format!("{seconds:.6}")]);
        }
        program::read_from(&mut command, &video.path)?;
        program::every_frame_once(&mut command, &Stop::default())?;
        let mut child = command
            .args(["-map", "0:v:0", "-vf", filters])
            .args(["-f", "rawvideo", "-"])
            .spawn()?;
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        let process = Process(Arc::new(Mutex::new(child)));
        let (Some(stdout), Some(stderr)) = (stdout, stderr) else {
            process.kill();
            return Err(VideoError::Stopped("Its output could not be read.".into()));
        };
        let (sender, log) = channel();
        thread::spawn(move || read_log(stderr, &sender));
        Ok(Self {
            process,
            stdout: Some(stdout),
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

    /// The next line about a frame, or `None` if ffmpeg has said everything or says
    /// nothing until the time given.
    fn next_info(&mut self, until: Option<Instant>) -> Option<FrameInfo> {
        loop {
            let log = match until {
                None => self.log.recv().map_err(RecvTimeoutError::from),
                Some(until) => {
                    let left = until.saturating_duration_since(Instant::now());
                    self.log.recv_timeout(left)
                }
            };
            match log.ok()? {
                Log::Line(Line::Frame(info)) => return Some(info),
                Log::Line(Line::TimeBase(base)) => self.base = Some(base),
                Log::Ended(said) => self.said = said,
            }
        }
    }

    /// Stop ffmpeg and wait until it has gone, but no longer than [`PATIENCE`].
    ///
    /// What was started may be a launcher, as some installers provide, and stopping
    /// that leaves the real ffmpeg running with the file open. With nowhere to write
    /// it ends too, and its other pipe closes when it does.
    fn close(&mut self) {
        // Already closed.
        if self.stdout.take().is_none() {
            return;
        }
        let until = Some(Instant::now() + PATIENCE);
        self.process.kill();
        while self.next_info(until).is_some() {}
        self.process.wait(until);
    }

    /// Stop, and say why in ffmpeg's words.
    fn stopped(&mut self) -> VideoError {
        self.close();
        VideoError::Stopped(self.said.clone())
    }

    /// After the last picture. A clean end leaves no line without a picture.
    fn finish(&mut self) -> Option<Result<Frame, VideoError>> {
        let succeeded = self.process.wait(None) == Some(true);
        // Its other pipe closes as it ends, unless something it started has it too.
        let until = Some(Instant::now() + PATIENCE);
        let clean = self.next_info(until).is_none() && self.read_any && succeeded;
        if clean {
            None
        } else {
            Some(Err(self.stopped()))
        }
    }

    /// `None` if it is shown before the first frame of the clip.
    fn frame(&mut self, data: Vec<u8>) -> Result<Option<Frame>, VideoError> {
        let Some(info) = self.next_info(None) else {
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
        self.began_whole |= !self.read_any && info.whole;
        self.read_any = true;
        let place = self.video.times().place(pts as f64 * base.value());
        Ok(place.map(|(index, time)| Frame {
            index,
            time,
            width: self.width,
            height: self.height,
            data,
        }))
    }
}

impl Drop for Reader {
    fn drop(&mut self) {
        self.close();
    }
}

impl Iterator for Reader {
    type Item = Result<Frame, VideoError>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let stdout = self.stdout.as_mut()?;
            let mut data = Vec::new();
            if data.try_reserve_exact(self.bytes).is_err() {
                let message = "There is not enough memory for a picture.";
                return Some(Err(VideoError::Stopped(message.into())));
            }
            let got = stdout.take(self.bytes as u64).read_to_end(&mut data);
            let frame = match got {
                Ok(n) if n == self.bytes => self.frame(data).transpose(),
                Ok(0) => return self.finish(),
                _ => Some(Err(self.stopped())),
            };
            if frame.is_some() {
                return frame;
            }
        }
    }
}
