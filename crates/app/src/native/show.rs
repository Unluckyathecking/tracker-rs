//! Delivers pictures for showing.

use super::engine::Teller;
use crate::model::{News, Picture};
use std::sync::mpsc::{Receiver, RecvError, TryRecvError};
use tracker_core::video::{self, Frames, Video, VideoError};

/// Wide enough for a window, and quick to pass around.
const MAX_WIDTH: usize = 1280;

/// Read on through this many pictures sooner than start ffmpeg again.
const WORTH_READING: usize = 60;

#[derive(Clone, Copy, Debug)]
pub struct Range {
    pub from: usize,
    pub to: usize,
}

/// Decoding under way.
struct Stream {
    frames: Frames,
    /// The next frame it should give.
    next: usize,
}

/// Deliver the ranges asked for until nobody asks any more. A newer range takes
/// the place of the one before.
pub fn run(video: &Video, ranges: &Receiver<Range>, tell: &Teller) {
    let mut stream = None;
    let mut wanted = ranges.recv();
    while let Ok(range) = wanted {
        wanted = match deliver(video, &mut stream, range, ranges, tell) {
            Ok(Some(newer)) => Ok(newer),
            Ok(None) => ranges.recv(),
            Err(Ended::Nobody) => return,
            Err(Ended::Video(why)) => {
                tell.tell(News::Failed(why.to_string()));
                stream = None;
                ranges.recv()
            }
        };
    }
}

enum Ended {
    Nobody,
    Video(VideoError),
}

impl From<VideoError> for Ended {
    fn from(why: VideoError) -> Self {
        Self::Video(why)
    }
}

impl From<RecvError> for Ended {
    fn from(_: RecvError) -> Self {
        Self::Nobody
    }
}

/// Deliver one range. Returns a newer one if it arrives meanwhile.
fn deliver(
    video: &Video,
    stream: &mut Option<Stream>,
    range: Range,
    ranges: &Receiver<Range>,
    tell: &Teller,
) -> Result<Option<Range>, Ended> {
    let near = |s: &Stream| (s.next..=s.next + WORTH_READING).contains(&range.from);
    let mut reading = match stream.take().filter(near) {
        Some(stream) => stream,
        None => Stream {
            frames: video.frames(
                range.from,
                video::Picture::Rgba {
                    max_width: MAX_WIDTH,
                },
            )?,
            next: range.from,
        },
    };
    while reading.next <= range.to {
        match latest(ranges) {
            Ok(None) => {}
            Ok(newer) => {
                *stream = Some(reading);
                return Ok(newer);
            }
            Err(ended) => return Err(ended),
        }
        // Some files end sooner than they say.
        let Some(frame) = reading.frames.next() else {
            return Ok(None);
        };
        let frame = frame?;
        reading.next = frame.index + 1;
        let picture = Picture {
            frame: frame.index,
            width: frame.width,
            height: frame.height,
            rgba: frame.data,
        };
        if !tell.tell(News::Picture(picture)) {
            return Err(Ended::Nobody);
        }
    }
    *stream = Some(reading);
    Ok(None)
}

/// The newest range waiting, if any.
fn latest(ranges: &Receiver<Range>) -> Result<Option<Range>, Ended> {
    let mut newest = None;
    loop {
        match ranges.try_recv() {
            Ok(range) => newest = Some(range),
            Err(TryRecvError::Empty) => return Ok(newest),
            Err(TryRecvError::Disconnected) => return Err(Ended::Nobody),
        }
    }
}
