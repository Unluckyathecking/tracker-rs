//! Following a clicked object through a video.

use crate::geom::{Cov2, Point};
use crate::project::Mark;
use crate::track::{Miss, Object, Tracker};
use crate::video::{Frame, Frames, Picture, Video, VideoError};
use thiserror::Error;

/// Stop after this many frames in a row without the object.
pub const GIVE_UP: usize = 10;

/// What was clicked. Without a radius the size is judged from the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub at: Point,
    pub radius: Option<f64>,
}

#[derive(Debug, Error)]
pub enum FollowError {
    #[error(transparent)]
    Video(#[from] VideoError),
    #[error("That point is outside the picture.")]
    Outside,
    #[error(
        "There is nothing to follow there. Click something that stands out from what is behind it."
    )]
    Nothing,
}

/// What happened in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub frame: usize,
    pub found: Result<Mark, Miss>,
}

/// Tracking under way. Each item is the next frame. It ends after frame `end`,
/// at the end of the video, or once the object has been missing for [`GIVE_UP`]
/// frames.
pub struct Run {
    frames: Frames,
    tracker: Tracker,
    radius: f64,
    end: usize,
}

impl Run {
    /// Find the object in frame `start`. This waits for the first picture, so
    /// call it away from any thread that draws.
    pub fn start(
        video: &Video,
        start: usize,
        end: usize,
        target: Target,
    ) -> Result<(Self, Mark), FollowError> {
        let (w, h) = (video.width as f64, video.height as f64);
        if !((0.0..w).contains(&target.at.x) && (0.0..h).contains(&target.at.y)) {
            return Err(FollowError::Outside);
        }
        let mut frames = video.frames(start, Picture::Yuv)?;
        let frame = frames.next().ok_or_else(ended)??;
        let time = frame.time;
        let image = frame.into_yuv().ok_or_else(ended)?;
        let object = match target.radius {
            Some(radius) => Object::sized(&image, target.at, radius),
            None => Object::under(&image, target.at),
        };
        let tracker = Tracker::new(&image, object, time).ok_or(FollowError::Nothing)?;
        let mark = Mark {
            time,
            pixel: object.centre,
            // The first place is right by definition; see `Mark::cov`.
            cov: Cov2::default(),
            radius: object.radius,
            by_hand: false,
        };
        let run = Self {
            frames,
            tracker,
            radius: object.radius,
            end,
        };
        Ok((run, mark))
    }

    /// Whether it stopped because the object was lost.
    pub fn gave_up(&self) -> bool {
        self.tracker.misses() >= GIVE_UP
    }

    fn step(&mut self, frame: Frame) -> Result<Step, VideoError> {
        let (index, time) = (frame.index, frame.time);
        let image = frame.into_yuv().ok_or_else(ended)?;
        let found = self.tracker.step(image, time).map(|fix| Mark {
            time,
            pixel: fix.centre,
            cov: fix.cov,
            radius: self.radius * fix.size,
            by_hand: false,
        });
        Ok(Step {
            frame: index,
            found,
        })
    }
}

fn ended() -> VideoError {
    VideoError::Stopped("No picture arrived.".into())
}

impl Iterator for Run {
    type Item = Result<Step, VideoError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.gave_up() {
            return None;
        }
        match self.frames.next()? {
            Ok(frame) if frame.index > self.end => None,
            Ok(frame) => Some(self.step(frame)),
            Err(why) => Some(Err(why)),
        }
    }
}
