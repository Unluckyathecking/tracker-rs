//! Following a clicked object through a video.

use crate::geom::{Cov2, Point};
use crate::image::Yuv;
use crate::project::{Mark, Project};
use crate::track::{Block, Both, Guess, Hold, Miss, Object};
use crate::video::{Frame, Frames, Picture, Video, VideoError};
use std::collections::BTreeMap;
use thiserror::Error;

/// Stop after this many frames in a row without the object.
pub const GIVE_UP: usize = 10;

/// What was clicked. Without a radius the size is judged from the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub at: Point,
    pub radius: Option<f64>,
}

/// A circle that was on show before anything was followed, so it is taken as it is. The two
/// are kept apart because only the first is known to lie on an outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Circle {
    /// Found by the program. Only for a [`Guess::Clear`] answer, or for one of the others
    /// once the user has chosen it.
    Found(Object),
    /// Drawn by the user.
    Drawn { centre: Point, radius: f64 },
}

#[derive(Debug, Error)]
pub enum FollowError {
    #[error(transparent)]
    Video(#[from] VideoError),
    #[error("That point is outside the picture.")]
    Outside,
    /// Any of these could be what was clicked, clearest first. To follow one, start on it as
    /// [`Circle::Found`].
    #[error("{}", unclear(.0))]
    Unclear(Vec<Object>),
    /// This is the only outline there, but its middle is far from what was clicked. To follow
    /// it, start on it as [`Circle::Found`].
    #[error(
        "The outline found there has its middle far from the place you clicked. If it is the object, choose it. If not, give the size of the one you want."
    )]
    Far(Object),
    #[error("The radius must be more than zero.")]
    Radius,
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
        "The place you clicked looks different from the rest of what is inside the outline around it. If that is the object, choose it. If not, give the size of the one you want."
    } else {
        "More than one object could be what you clicked. Choose the outline that fits it, or give its size."
    }
}

/// Follows one click through pictures given to it one at a time, whoever decodes
/// them. [`Run`] does the same for a whole video.
pub struct Follower {
    tracker: Both,
    /// The rectangle followed, where it was last found, unless it is the circle.
    block: Option<Block>,
    /// Size when clicked.
    radius: f64,
    run: u32,
    /// Whether it was found in any picture after the click.
    found: bool,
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
        let centre = target.at;
        if !is_inside(image, centre) {
            return Err(FollowError::Outside);
        }
        let circle = match target.radius {
            Some(radius) => Circle::Drawn { centre, radius },
            None => match Object::guess(image, centre) {
                Guess::Clear(object) => Circle::Found(object),
                Guess::Unclear(choices) => return Err(FollowError::Unclear(choices)),
                Guess::Far(object) => return Err(FollowError::Far(object)),
                Guess::Nothing => return Err(FollowError::Nothing),
            },
        };
        Self::start_on(image, time, circle, run)
    }

    /// As [`start`](Self::start), but do not judge what was meant: the first mark is the
    /// circle itself. A circle that was drawn on a block is only the way to say which block,
    /// so then [`Self::block`] is what is followed.
    pub fn start_on(
        image: &Yuv,
        time: f64,
        circle: Circle,
        run: u32,
    ) -> Result<(Self, Mark), FollowError> {
        let object = match circle {
            Circle::Found(object) => object,
            Circle::Drawn { centre, .. } if !is_inside(image, centre) => {
                return Err(FollowError::Outside);
            }
            Circle::Drawn { centre, radius } if radius.is_finite() && radius > 0.0 => {
                Object::sized(image, centre, radius)
            }
            Circle::Drawn { .. } => return Err(FollowError::Radius),
        };
        // One that was found lies on a round outline already.
        let block = match circle {
            Circle::Found(_) => None,
            Circle::Drawn { .. } => Block::around(image, &object),
        };
        let tracker = Both::new(image, object, block, time).ok_or(FollowError::Nothing)?;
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
            block,
            radius: object.radius,
            run,
            found: false,
        };
        Ok((follower, mark))
    }

    /// Look for the object in the next picture.
    pub fn step(&mut self, image: Yuv, time: f64) -> Result<Mark, Miss> {
        let fix = self.tracker.step(image, time)?;
        self.found = true;
        self.block = self
            .tracker
            .block()
            .map(|block| block.posed(fix.angle, fix.size));
        Ok(Mark {
            time,
            pixel: fix.centre,
            cov: fix.cov,
            radius: self.radius * fix.size,
            run: Some(self.run),
        })
    }

    /// The rectangle that was followed instead of the circle, where it was last found.
    pub fn block(&self) -> Option<Block> {
        self.block
    }

    /// Whether the circle is still on the part that was clicked, as of the last picture.
    pub fn hold(&self) -> Hold {
        self.tracker.hold()
    }

    /// Whether the object has been missed in every picture since the click.
    pub fn led_nowhere(&self) -> bool {
        !self.found && self.tracker.misses() > 0
    }

    /// Whether the object has been missing for so long that only a new click helps.
    pub fn gave_up(&self) -> bool {
        self.tracker.misses() >= GIVE_UP
    }
}

fn is_inside(image: &Yuv, place: Point) -> bool {
    let (w, h) = (image.width as f64, image.height as f64);
    (0.0..w).contains(&place.x) && (0.0..h).contains(&place.y)
}

/// Follow several things at once, each from its circle in frame `start` until it is lost or
/// leaves the picture. `is_wanted` is asked at each picture, and what there is until then is
/// given back when it says no. The first mark of each is its circle. One that has nothing to
/// go by has no marks.
pub fn together(
    video: &Video,
    (start, end): (usize, usize),
    circles: &[(Point, f64)],
    run: u32,
    is_wanted: &dyn Fn() -> bool,
) -> Result<Vec<BTreeMap<usize, Mark>>, FollowError> {
    let mut going: Vec<Option<Follower>> = Vec::new();
    let mut marks = vec![BTreeMap::new(); circles.len()];
    for picture in video.frames(start, Picture::Yuv)? {
        let picture = picture?;
        let (frame, time) = (picture.index, picture.time);
        if going.is_empty() && frame != start {
            break;
        }
        if frame > end || !is_wanted() {
            break;
        }
        let Some(image) = picture.into_yuv() else {
            continue;
        };
        if going.is_empty() {
            for ((centre, radius), marks) in circles.iter().zip(&mut marks) {
                let circle = Circle::Drawn {
                    centre: *centre,
                    radius: *radius,
                };
                let begun = Follower::start_on(&image, time, circle, run).ok();
                going.push(begun.map(|(follower, mark)| {
                    marks.insert(frame, mark);
                    follower
                }));
            }
            continue;
        }
        for (slot, marks) in going.iter_mut().zip(&mut marks) {
            let Some(follower) = slot else {
                continue;
            };
            if let Ok(mark) = follower.step(image.clone(), time) {
                marks.insert(frame, mark);
            } else if follower.gave_up() {
                *slot = None;
            }
        }
        if going.iter().all(Option::is_none) {
            break;
        }
    }
    if going.is_empty() && !circles.is_empty() && is_wanted() {
        return Err(FollowError::NoPicture(start));
    }
    Ok(marks)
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
    /// The first frame where the circle can have begun to slide along the object, in the one
    /// step that finds out that it may have.
    pub slid: Option<usize>,
    /// The rectangle that was followed instead of the circle.
    pub block: Option<Block>,
}

/// Following under way. The first item is the frame that was clicked, and each
/// item after it is the next frame. It ends after frame `end`, at the end of the
/// video, or when the follower gives up.
pub struct Run {
    follower: Follower,
    clicked: Option<Step>,
    frames: Frames,
    end: usize,
    /// The first frame since the circle was last known to be on the same part.
    unsure: Option<usize>,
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
        Self::begin(video, start, end, |picture, time| {
            Follower::start(picture, time, target, run)
        })
    }

    /// As [`start`](Self::start), from a circle that was on show in that frame.
    pub fn start_on(
        video: &Video,
        start: usize,
        end: usize,
        circle: Circle,
        run: u32,
    ) -> Result<Self, FollowError> {
        Self::begin(video, start, end, |picture, time| {
            Follower::start_on(picture, time, circle, run)
        })
    }

    fn begin(
        video: &Video,
        start: usize,
        end: usize,
        follower: impl FnOnce(&Yuv, f64) -> Result<(Follower, Mark), FollowError>,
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
        let (follower, mark) = follower(&picture, time)?;
        let end = end.min(video.frame_count() - 1);
        let clicked = Step {
            frame: start,
            found: Ok(mark),
            end,
            picture,
            slid: None,
            block: follower.block(),
        };
        Ok(Self {
            follower,
            clicked: Some(clicked),
            frames,
            end,
            unsure: None,
        })
    }

    /// Whether it stopped because the object was lost.
    pub fn gave_up(&self) -> bool {
        self.follower.gave_up()
    }

    /// Whether the object has been missed in every frame since the click. If so when the run
    /// has ended, for whatever reason, see [`Project::take_back_click`].
    pub fn led_nowhere(&self) -> bool {
        self.follower.led_nowhere()
    }

    fn step(&mut self, frame: Frame) -> Result<Step, VideoError> {
        let (index, time) = (frame.index, frame.time);
        let picture = frame.into_yuv().ok_or_else(ended)?;
        let found = self.follower.step(picture.clone(), time);
        let hold = if found.is_ok() {
            self.follower.hold()
        } else {
            Hold::Unsure
        };
        self.unsure = match hold {
            Hold::Firm => None,
            Hold::Unsure | Hold::Slid => self.unsure.or(Some(index)),
        };
        Ok(Step {
            frame: index,
            found,
            end: self.end,
            picture,
            slid: self.unsure.filter(|_| hold == Hold::Slid),
            block: self.follower.block(),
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

/// What to say when [`Project::take_back_click`] has taken a mark away.
pub const TAKEN_BACK: &str = "The object was lost straight after the click, so nothing was followed and the point there was removed.";

/// What helps if the object was lost in a blur. It does not say that it was.
pub const IF_BLURRED: &str =
    "If it is a blur here, film with more light, or at 60 pictures a second or more.";

/// Radii from one picture to the next from which an object may well be a blur.
const FAST: f64 = 2.0;

/// Pictures between two places that still tell how fast the object was at the end.
const NEAR: usize = 2;

/// [`IF_BLURRED`], if following lost the object straight after the click because it could not
/// make it out. No speed is known then, but the words claim nothing.
pub fn if_blurred_at_once(why: Miss) -> Option<&'static str> {
    matches!(why, Miss::Unlike | Miss::Vague).then_some(IF_BLURRED)
}

impl Project {
    /// Take the clicked mark away. Only for a run that has ended and [led
    /// nowhere](Run::led_nowhere): nothing shows that the right thing was found there, so it
    /// must not count in a curve. Gives that mark, to show with [`TAKEN_BACK`].
    pub fn take_back_click(&mut self, object: usize, clicked: usize) -> Option<Mark> {
        let marks = &mut self.objects[object].marks;
        marks.get(&clicked).filter(|mark| mark.is_click())?;
        marks.remove(&clicked)
    }

    /// [`IF_BLURRED`], if following could not make the object out in frame `lost` and it had
    /// moved fast just before. Places put by hand do not count.
    pub fn if_blurred(&self, object: usize, lost: usize, why: Miss) -> Option<&'static str> {
        let marks = &self.objects[object].marks;
        let mut earlier = marks.range(..lost).rev().filter(|(_, m)| m.run.is_some());
        let (last, end) = earlier.next()?;
        let (before, start) = earlier.next()?;
        let clicked = marks.values().find(|m| m.is_click() && m.run == end.run)?;
        let pictures = last - before;
        let step = end.pixel.distance(start.pixel) / pictures as f64;
        let is_near = last + 1 == lost && pictures <= NEAR;
        let is_fast = step >= FAST * clicked.radius;
        if_blurred_at_once(why).filter(|_| is_near && is_fast)
    }

    /// Keep what a step found.
    ///
    /// A click starts afresh, so what tracking found before in the frames ahead goes,
    /// even if this run then stops early: it may have been the wrong object. Places
    /// put by hand stay, as they correct the tracking, unless the user has now
    /// clicked the object in that very frame.
    ///
    /// Around a miss, places are marked for the user to check, and so are all from where the
    /// circle may have slid along the object, or all if it moves fast for its size; see
    /// [`Project::to_check`].
    pub fn record(&mut self, object: usize, step: &Step) {
        let by_hand = |mark: &Mark| mark.run.is_none();
        let old = self.objects[object].marks.get(&step.frame);
        let is_corrected = old.is_some_and(by_hand);
        match step.found {
            Ok(mark) if mark.is_click() => {
                self.put(object, step.frame, mark);
                self.objects[object].outline(step.frame, step.block);
                let object = &mut self.objects[object];
                let ahead = |frame: usize| frame > step.frame && frame <= step.end;
                object.marks.retain(|f, m| !ahead(*f) || by_hand(m));
                object.missed.retain(|f| !ahead(*f));
                object.to_check.retain(|f| !ahead(*f));
                // The reasons go with the last place that they were given for.
                object.hard_to_follow &= !object.to_check.is_empty();
                object.was_lost &= !object.to_check.is_empty();
                object.may_have_slid &= !object.to_check.is_empty();
            }
            Ok(_) if is_corrected => {}
            Ok(mark) => {
                self.put(object, step.frame, mark);
                self.objects[object].outline(step.frame, step.block);
                self.objects[object].doubt_if_fast(step.frame);
                self.objects[object].doubt_after_miss(step.frame);
            }
            Err(_) => {
                let object = &mut self.objects[object];
                if !is_corrected {
                    object.marks.remove(&step.frame);
                    object.missed.insert(step.frame);
                }
                // Counted from the places that are left.
                object.doubt_before_miss(step.frame);
                // Not a place to look at, but `doubt_after_miss` has to know of it even
                // where the user has put one, as such a frame is not in `missed`.
                object.doubt(step.frame);
            }
        }
        // Storing a place takes the doubt from it, so this is last.
        if let Some(from) = step.slid {
            self.objects[object].doubt_if_slid(from, step.frame);
        }
    }
}
