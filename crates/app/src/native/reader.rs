//! Reads the open clip, for showing it and for following something in it.
//!
//! One thread does both, so that a clip has at most one ffmpeg at a time.

use super::in_use::InUse;
use super::orders::{Follow, Order, Orders, Show};
use super::tell::Teller;
use super::{BROKEN, guarded};
use crate::model::{News, Picture};
use std::sync::Arc;
use tracker_core::follow::{FollowError, Run};
use tracker_core::image::Yuv;
use tracker_core::video::{self, Frames, Video, VideoError};

/// Read on through this many pictures sooner than start ffmpeg again.
const WORTH_READING: usize = 60;

/// Go on after damage this many times in one request. A clip that is damaged all
/// over would keep starting ffmpeg.
const MOST_RESTARTS: usize = 5;

pub struct Reader {
    video: Video,
    orders: Arc<Orders>,
    files: InUse,
    tell: Teller,
    /// Kept after a request, as the next one mostly goes on from there.
    stream: Option<Stream>,
}

/// Decoding under way.
struct Stream {
    frames: Frames,
    /// The next frame it should give.
    next: usize,
}

impl Reader {
    pub fn new(video: Video, orders: Arc<Orders>, files: InUse, tell: Teller) -> Self {
        Self {
            video,
            orders,
            files,
            tell,
            stream: None,
        }
    }

    /// Follow orders until the clip is closed.
    pub fn run(mut self) {
        while let Some(order) = self.orders.next() {
            match order {
                Order::Show(show) => self.show(show),
                Order::Follow(follow) => {
                    self.stream = None;
                    self.follow(&follow);
                }
            }
        }
    }

    /// Do something that waits for ffmpeg.
    fn waiting<T>(&self, work: impl FnOnce() -> T) -> T {
        let _using = self.files.now(&self.video.path);
        work()
    }

    fn show(&mut self, show: Show) {
        let finished = guarded(|| self.deliver(show)).unwrap_or(true);
        if finished {
            self.orders.done(show.request);
            self.tell.tell(News::Shown {
                request: show.request,
            });
        }
    }

    /// Deliver what can be shown of a request. Returns `false` if something more
    /// urgent came up. Frames that cannot be read are missing from what is
    /// delivered, and the window says so.
    fn deliver(&mut self, show: Show) -> bool {
        let near = |s: &Stream| (s.next..=s.next + WORTH_READING).contains(&show.from);
        let mut stream = self.stream.take().filter(near);
        let mut next = show.from;
        let mut restarts = 0;
        while next <= show.to {
            if !self.orders.still_showing(show.request) {
                self.stream = stream;
                return false;
            }
            let running = stream.is_some();
            let Ok(mut from) = stream.take().map_or_else(|| self.start(next), Ok) else {
                return true;
            };
            let Some(Ok(frame)) = self.waiting(|| from.frames.next()) else {
                // What follows the damage may be readable. A new start goes to the
                // next picture that is, so if that gives none there are no more.
                if running && restarts < MOST_RESTARTS {
                    restarts += 1;
                    next = next.max(from.next);
                    continue;
                }
                return true;
            };
            let index = frame.index;
            from.next = index + 1;
            stream = Some(from);
            if index < next {
                continue;
            }
            next = index + 1;
            if let Some(image) = frame.into_yuv() {
                let frame = index;
                self.tell.tell(News::Picture(Picture { frame, image }));
            }
            self.orders.go_on_from(show.request, next);
        }
        self.stream = stream;
        true
    }

    fn start(&self, next: usize) -> Result<Stream, VideoError> {
        let frames = self.waiting(|| self.video.frames(next, video::Picture::Yuv))?;
        Ok(Stream { frames, next })
    }

    fn follow(&self, order: &Follow) {
        let news = match guarded(|| self.steps(order)) {
            Some(Ok(())) => News::FollowingEnded,
            Some(Err(FollowError::Unclear(outlines))) => News::Unclear(outlines),
            Some(Err(why)) => News::FollowingFailed(why.to_string()),
            None => News::FollowingFailed(BROKEN.into()),
        };
        order.tell.tell(news);
    }

    /// Tell each step until the run ends or is stopped.
    fn steps(&self, order: &Follow) -> Result<(), FollowError> {
        let Follow {
            start,
            target,
            run,
            ref tell,
        } = *order;
        let mut steps = self.waiting(|| Run::start(&self.video, start, usize::MAX, target, run))?;
        while let Some(step) = self.waiting(|| steps.next()) {
            let mut step = step?;
            let nothing = Yuv {
                width: 0,
                height: 0,
                data: Vec::new(),
            };
            tell.picture_if_wanted(Picture {
                frame: step.frame,
                image: std::mem::replace(&mut step.picture, nothing),
            });
            if !tell.tell(News::Step(step)) {
                break;
            }
        }
        Ok(())
    }
}
