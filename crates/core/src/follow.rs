//! Following a clicked object through a video.

use crate::geom::{Cov2, Point};
use crate::image::Yuv;
use crate::project::{Mark, Project, TrackedObject};
use crate::track::{Guess, Miss, Object, Tracker};
use crate::video::{Frame, Frames, Picture, Video, VideoError};
use thiserror::Error;

/// Stop after this many frames in a row without the object, or sooner; see
/// [`Follower::gave_up`].
pub const GIVE_UP: usize = 10;

/// After a miss, an object of at least this radius in pixels, moving no further than
/// this many radii from one picture to the next, is looked for in the pictures that
/// follow. Any other is too often mistaken for something else, so only a click will do.
const LARGE: f64 = 10.0;
const SLOW: f64 = 1.0;

/// Moving more radii than this from one picture to the next, an object can be smeared
/// so much that it is placed wrongly without any sign of it.
const FAST: f64 = 3.0;

/// Above this many it is followed, but wrong now and then. A miss soon shows that, unless
/// the run ends first.
const SMEARED: f64 = 2.0;

/// If the movement of an object smaller than [`LARGE`] changes by more radii than this
/// from one picture to the next, something nearby may have been taken for it.
const SUDDEN: f64 = 2.0;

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
    /// Any of these could be what was clicked, clearest first. To follow one, click
    /// its centre and give its radius.
    #[error("{}", unclear(.0))]
    Unclear(Vec<Object>),
    #[error("The radius must be more than zero.")]
    Radius,
    /// What is behind it would soon hold on to the circle.
    #[error(
        "That circle holds only part of something, or something too faint or smeared to follow. Draw it round the whole object, or mark the object by hand."
    )]
    Cut,
    #[error("The last frame to search comes before the frame that was clicked.")]
    Order,
    #[error("Frame {0} of this video cannot be shown, so nothing can be followed from it.")]
    NoPicture(usize),
    #[error(
        "Nothing there has a clear outline. Click something that stands out from what is behind it, or give its size."
    )]
    Nothing,
}

fn unclear(choices: &[Object]) -> &'static str {
    if choices.len() == 1 {
        "The place you clicked looks different from the rest of the outline around it. If that is the object, choose it. If not, give the size of the one you want."
    } else {
        "More than one object could be what you clicked. Choose the outline that fits it, or give its size."
    }
}

/// Follows one click through pictures given to it one at a time, whoever decodes
/// them. [`Run`] does the same for a whole video.
pub struct Follower {
    tracker: Tracker,
    /// Size when clicked.
    radius: f64,
    run: u32,
    last: Mark,
    /// Pixels moved from picture to picture, once it has been found again.
    moved: Option<Point>,
    /// Why no later place can be trusted.
    stopped: Option<Miss>,
}

impl Follower {
    /// Find the object that was clicked. Marks get the number `run`, which must be
    /// new to the object; see [`TrackedObject::next_run`](crate::project::TrackedObject::next_run).
    pub fn start(
        image: &Yuv,
        time: f64,
        target: Target,
        run: u32,
    ) -> Result<(Self, Mark), FollowError> {
        let (w, h) = (image.width as f64, image.height as f64);
        if !((0.0..w).contains(&target.at.x) && (0.0..h).contains(&target.at.y)) {
            return Err(FollowError::Outside);
        }
        let object = match target.radius {
            Some(radius) if radius.is_finite() && radius > 0.0 => {
                let object = Object::sized(image, target.at, radius);
                if object.is_cut(image) {
                    return Err(FollowError::Cut);
                }
                object
            }
            Some(_) => return Err(FollowError::Radius),
            None => match Object::guess(image, target.at) {
                Guess::Clear(object) => object,
                Guess::Unclear(choices) => return Err(FollowError::Unclear(choices)),
                Guess::Nothing => return Err(FollowError::Nothing),
            },
        };
        let tracker = Tracker::new(image, object, time).ok_or(FollowError::Nothing)?;
        let mark = Mark {
            time,
            pixel: object.centre,
            // The rest of the run is measured against this place; see `Mark::cov`.
            cov: Cov2::default(),
            radius: object.radius,
            run: Some(run),
        };
        let follower = Self {
            tracker,
            radius: object.radius,
            run,
            last: mark,
            moved: None,
            stopped: None,
        };
        Ok((follower, mark))
    }

    /// Look for the object in the next picture.
    pub fn step(&mut self, image: Yuv, time: f64) -> Result<Mark, Miss> {
        let pictures = (self.tracker.misses() + 1) as f64;
        let fix = self.tracker.step(image, time)?;
        let mark = Mark {
            time,
            pixel: fix.centre,
            cov: fix.cov,
            radius: self.radius * fix.size,
            run: Some(self.run),
        };
        let moved = (mark.pixel - self.last.pixel) * (1.0 / pictures);
        let is_sudden = |before: Point| moved.distance(before) > SUDDEN * mark.radius;
        if moved.length() > FAST * mark.radius {
            self.stopped = Some(Miss::Fast);
        } else if mark.radius < LARGE && self.moved.is_some_and(is_sudden) {
            self.stopped = Some(Miss::Ambiguous);
        }
        if let Some(why) = self.stopped {
            return Err(why);
        }
        self.moved = Some(moved);
        self.last = mark;
        Ok(mark)
    }

    /// Whether only a new click helps: the object has been missing for long, it is
    /// missing and too small or too fast to be told from something else, or it moves in a
    /// way that cannot be followed at all.
    pub fn gave_up(&self) -> bool {
        let known_again = self.last.radius >= LARGE
            && self
                .moved
                .is_some_and(|m| m.length() <= SLOW * self.last.radius);
        let patience = if known_again { GIVE_UP } else { 1 };
        self.stopped.is_some() || self.tracker.misses() >= patience
    }
}

/// What happened in one frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub frame: usize,
    pub found: Result<Mark, Miss>,
    /// The last frame of the video that this run may search.
    pub end: usize,
    /// The picture searched, so that showing it needs no second decoding.
    pub picture: Yuv,
}

/// Following under way. The first item is the frame that was clicked, and each
/// item after it is the next frame. It ends after frame `end`, at the end of the
/// video, or when the follower gives up.
pub struct Run {
    follower: Follower,
    clicked: Option<Step>,
    frames: Frames,
    end: usize,
}

impl Run {
    /// Find the object in frame `start`. This waits for the first picture, so call
    /// it away from any thread that draws.
    pub fn start(
        video: &Video,
        start: usize,
        end: usize,
        target: Target,
        run: u32,
    ) -> Result<Self, FollowError> {
        if end < start {
            return Err(FollowError::Order);
        }
        let mut frames = video.frames(start, Picture::Yuv)?;
        let frame = frames.next().ok_or(FollowError::NoPicture(start))??;
        // A damaged clip can begin later than asked. The click was not made there.
        if frame.index != start {
            return Err(FollowError::NoPicture(start));
        }
        let time = frame.time;
        let picture = frame.into_yuv().ok_or_else(ended)?;
        let (follower, mark) = Follower::start(&picture, time, target, run)?;
        let end = end.min(video.frame_count() - 1);
        let clicked = Step {
            frame: start,
            found: Ok(mark),
            end,
            picture,
        };
        Ok(Self {
            follower,
            clicked: Some(clicked),
            frames,
            end,
        })
    }

    /// Whether it stopped because the object was lost.
    pub fn gave_up(&self) -> bool {
        self.follower.gave_up()
    }

    fn step(&mut self, frame: Frame) -> Result<Step, VideoError> {
        let (index, time) = (frame.index, frame.time);
        let picture = frame.into_yuv().ok_or_else(ended)?;
        Ok(Step {
            frame: index,
            found: self.follower.step(picture.clone(), time),
            end: self.end,
            picture,
        })
    }
}

fn ended() -> VideoError {
    VideoError::Stopped("No picture arrived.".into())
}

impl Iterator for Run {
    type Item = Result<Step, VideoError>;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(clicked) = self.clicked.take() {
            return Some(Ok(clicked));
        }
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

/// Whether an object has come far since the place before this one.
fn is_smeared(object: &TrackedObject, frame: usize, mark: &Mark) -> bool {
    let before = object.marks.range(..frame).next_back();
    before.is_some_and(|(earlier, m)| {
        let pictures = (frame - earlier) as f64;
        mark.pixel.distance(m.pixel) > SMEARED * mark.radius * pictures
    })
}

impl Project {
    /// Keep what a step found.
    ///
    /// A click starts afresh, so what tracking found before in the frames ahead goes,
    /// even if this run then stops early: it may have been the wrong object. Places
    /// put by hand stay, as they correct the tracking, unless the user has now
    /// clicked the object in that very frame.
    ///
    /// Around a miss, and at the end if the object is fast there, places are marked for
    /// the user to check; see [`Project::to_check`]. A run that is stopped before `end`
    /// has to be ended with [`Self::end_run`].
    pub fn record(&mut self, object: usize, step: &Step) {
        let by_hand = |mark: &Mark| mark.run.is_none();
        let old = self.objects[object].marks.get(&step.frame);
        let is_corrected = old.is_some_and(by_hand);
        match step.found {
            Ok(mark) if mark.is_click() => {
                self.put(object, step.frame, mark);
                let object = &mut self.objects[object];
                let ahead = |frame: usize| frame > step.frame && frame <= step.end;
                object.marks.retain(|f, m| !ahead(*f) || by_hand(m));
                object.missed.retain(|f| !ahead(*f));
                object.to_check.retain(|f| !ahead(*f));
            }
            Ok(_) if is_corrected => {}
            Ok(mark) => {
                self.put(object, step.frame, mark);
                self.objects[object].doubt_after_miss(step.frame);
            }
            Err(why) => {
                let doubted = match why {
                    Miss::Apart { back } => back,
                    _ => 0,
                };
                let object = &mut self.objects[object];
                for frame in step.frame.saturating_sub(doubted)..=step.frame {
                    if !object.marks.get(&frame).is_some_and(by_hand) {
                        object.marks.remove(&frame);
                        object.missed.insert(frame);
                    }
                }
                // Counted from the places that are left.
                object.doubt_before_miss(step.frame);
                // Not a place to look at, but `doubt_after_miss` has to know of it even
                // where the user has put one, as such a frame is not in `missed`.
                object.to_check.insert(step.frame);
            }
        }
        if step.frame == step.end {
            self.end_run(object, step.frame);
        }
    }

    /// Nothing after frame `last` was searched. If the object is fast there, the next
    /// picture might have shown that it was already lost, so the user has to check.
    pub fn end_run(&mut self, object: usize, last: usize) {
        let object = &mut self.objects[object];
        let mut earlier = object.marks.range(..=last).rev();
        let place = earlier.find(|(_, mark)| mark.run.is_some());
        if place.is_some_and(|(frame, mark)| is_smeared(object, *frame, mark)) {
            object.doubt_before_miss(last + 1);
        }
    }
}
