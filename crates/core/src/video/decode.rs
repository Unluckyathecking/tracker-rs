//! Pictures from ffmpeg, read ahead on another thread.

use super::log::{FrameInfo, Line, parse};
use super::run::{PATIENCE, Stop};
use super::{Frame, Frames, Picture, Ratio, Source, Video, VideoError, program};
use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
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
pub(super) struct Stream {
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
        let filters = filters(picture, video, ffmpeg.stretched);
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
        let wanted = move |frame: &Result<Frame, _>| !matches!(frame, Ok(f) if f.index < start);
        let process = reader.process.clone();
        let frames = first.into_iter().chain(reader).enumerate().map(place);
        Ok(Self::of(process, frames.filter(wanted)))
    }

    /// Read ahead. The pictures have to come from this process, and end once it is stopped.
    fn of(
        process: Process,
        frames: impl Iterator<Item = Result<Frame, VideoError>> + Send + 'static,
    ) -> Self {
        let (sender, pictures) = sync_channel(AHEAD);
        let (working, finished) = channel::<()>();
        thread::spawn(move || {
            for frame in frames {
                let failed = frame.is_err();
                if sender.send(frame).is_err() || failed {
                    break;
                }
            }
            // The reader is gone by now, and has waited for ffmpeg.
            drop(working);
        });
        Self {
            process,
            pictures: Some(pictures),
            finished,
        }
    }
}

/// Pictures that `feed` hands to an ffmpeg of its own, whose command is ready but for what
/// comes out. Each has to have the time of its frame in `video`. Those that cannot be
/// decoded are passed over, even if that is all of them.
pub(super) fn fed(
    mut command: Command,
    video: &Video,
    picture: Picture,
    filters: &str,
    feed: impl FnOnce(&mut ChildStdin) -> io::Result<()> + Send + 'static,
) -> Result<Stream, VideoError> {
    command.stdin(Stdio::piped());
    // Read again by the size as shown, which may be smaller than the pictures.
    let filters = format!("{filters},{}", self::filters(picture, video, false));
    let mut reader = Reader::over(command, video, picture, &filters)?;
    let is_fed = Arc::new(AtomicBool::new(false));
    reader.is_fed = Some(is_fed.clone());
    let stdin = reader.process.child().stdin.take();
    if let Some(mut stdin) = stdin {
        // ffmpeg only hears of the end once this is gone, which is after it is noted.
        thread::spawn(move || is_fed.store(feed(&mut stdin).is_ok(), Ordering::SeqCst));
    }
    Ok(Stream::of(reader.process.clone(), reader))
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ended {
    Well,
    Complaining,
    /// Not by its own choice.
    Crashed,
}

impl Ended {
    fn with(status: ExitStatus) -> Self {
        match status.code() {
            Some(0) => Self::Well,
            // Windows has large ones for a crash. Others have none.
            Some(1..=255) => Self::Complaining,
            _ => Self::Crashed,
        }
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

    /// Wait for it to finish, and say how it did. `None` if it is still
    /// going at the time given.
    fn wait(&self, until: Option<Instant>) -> Option<Ended> {
        const PAUSE: Duration = Duration::from_millis(2);
        loop {
            // Held only for a moment, as someone else may want to stop it.
            let status = self.child().try_wait();
            match status {
                Ok(None) if until.is_some_and(|until| Instant::now() >= until) => return None,
                Ok(None) => thread::sleep(PAUSE),
                Ok(Some(status)) => return Some(Ended::with(status)),
                Err(_) => return Some(Ended::Crashed),
            }
        }
    }
}

fn filters(picture: Picture, video: &Video, stretched: bool) -> String {
    let (width, height) = picture.size(video.width, video.height);
    let resize = stretched || (width, height) != (video.width, video.height);
    let scale = if resize {
        format!("scale={width}:{height},setsar=1,")
    } else {
        String::new()
    };
    let format = match picture {
        Picture::Yuv => "format=yuv420p".into(),
        Picture::Rgba { .. } => {
            let matrix = colour_matrix(video.width, video.height);
            format!("scale=in_color_matrix={matrix}:flags={EXACT},format=rgba")
        }
    };
    format!("{scale}showinfo=checksum=0,{format}")
}

/// Without these ffmpeg is faster but makes grey a little pink.
pub(super) const EXACT: &str = "bicubic+accurate_rnd+full_chroma_int";

/// How the colours of a video of this size are stored. The window goes by the size too,
/// in `model/colour.rs`, as do players if a file does not say.
pub(super) fn colour_matrix(width: usize, height: usize) -> &'static str {
    match width.min(height) {
        720.. => "bt709",
        _ => "smpte170m",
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
    /// If the program hands over the pictures, whether ffmpeg has taken them all. Then it
    /// is no failure to get few of them back, or none.
    is_fed: Option<Arc<AtomicBool>>,
}

impl Reader {
    fn start(
        video: &Video,
        seek: Option<f64>,
        picture: Picture,
        filters: &str,
    ) -> Result<Self, VideoError> {
        let mut command = program::command()?;
        command.args(["-loglevel", "info", "-copyts"]);
        if let Some(seconds) = seek {
            // ffmpeg's own trimming after a seek is wrong for files that do not
            // start at zero or whose clock is coarse, so take every picture.
            command.args(["-noaccurate_seek", "-seek_timestamp", "1"]);
            command.args(["-ss", &format!("{seconds:.6}")]);
        }
        program::read_from(&mut command, &video.path)?;
        Self::over(command, video, picture, filters)
    }

    /// Run a command that ends with what it reads.
    fn over(
        mut command: Command,
        video: &Video,
        picture: Picture,
        filters: &str,
    ) -> Result<Self, VideoError> {
        let (width, height) = picture.size(video.width, video.height);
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
            is_fed: None,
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
        let ended = self.process.wait(None);
        // Its other pipe closes as it ends, unless something it started has it too.
        let until = Some(Instant::now() + PATIENCE);
        let is_whole = match &self.is_fed {
            None => self.read_any && ended == Some(Ended::Well),
            // It goes on to the end past damaged pictures, and only complains if there was
            // no other.
            Some(is_fed) => {
                let is_well = match ended {
                    Some(Ended::Well) => true,
                    Some(Ended::Complaining) => !self.read_any,
                    _ => false,
                };
                is_well && is_fed.load(Ordering::SeqCst)
            }
        };
        let clean = self.next_info(until).is_none() && is_whole;
        if clean {
            None
        } else {
            Some(Err(self.stopped()))
        }
    }

    fn frame(&mut self, data: Vec<u8>) -> Result<Frame, VideoError> {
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
        let (index, time) = self.video.times().place(pts as f64 * base.value());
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

impl Drop for Reader {
    fn drop(&mut self) {
        self.close();
    }
}

impl Iterator for Reader {
    type Item = Result<Frame, VideoError>;

    fn next(&mut self) -> Option<Self::Item> {
        let stdout = self.stdout.as_mut()?;
        let mut data = Vec::new();
        if data.try_reserve_exact(self.bytes).is_err() {
            let message = "There is not enough memory for a picture.";
            return Some(Err(VideoError::Stopped(message.into())));
        }
        let got = stdout.take(self.bytes as u64).read_to_end(&mut data);
        match got {
            Ok(n) if n == self.bytes => Some(self.frame(data)),
            Ok(0) => self.finish(),
            _ => Some(Err(self.stopped())),
        }
    }
}
