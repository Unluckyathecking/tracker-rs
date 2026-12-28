//! Everything a user has set and measured for one video.

mod bounce;
mod check;
mod file;
mod moving;
mod noted;
mod parts;
mod recovery;
mod room;
mod same;
mod to_check;
mod write;

pub use bounce::{Bounce, MOST_BOUNCES};
pub(crate) use bounce::{is_inside, part_of};
pub(crate) use check::cleaned;
pub use check::{LONGEST, is_unseen, quoted};
pub use file::ProjectError;
pub(crate) use file::plain_name;
pub use moving::{CameraMoves, FixedPoint};
pub use noted::Note;
pub use parts::UNITS;
pub use recovery::{LeftBehind, Recoverable, WorkingCopy, recoverable};
pub use room::Parts;
pub use same::has_same;
pub(crate) use to_check::not_checked;
pub use to_check::{BEFORE_A_MISS, FAST, Reason, ToCheck};
pub use write::{flush, write_whole};

use crate::calibration::{CLICK_SIGMA, Calibration, CalibrationError, Mapping};
use crate::fit::Model;
use crate::geom::{Cov2, Measured, Point};
use crate::kinematics::DEFAULT_WINDOW;
use crate::notation;
use crate::sequence::Numbered;
use crate::steady::Steady;
use crate::track::Block;
use crate::video::{PICTURE_RATE, Video};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::NonZeroUsize;

/// One video, how it was filmed, and the objects measured in it.
///
/// A tool of the window keeps what it needs in [`Project::tools`], through
/// [`Project::part`] and [`Project::set_part`], and changes nothing here. Anything
/// else that is new gets one field of its own, optional or marked
/// `#[serde(default)]`, so that files without it still open. Put limits on its
/// numbers and texts in `check.rs`, and raise the version in `file.rs`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub clip: Clip,
    /// Which numbers its pictures have, if it is not a video but pictures in files of
    /// their own. The clip then has the name of the first one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pictures: Option<Numbered>,
    /// Frames a second when filmed, if the file plays back slower than life. For pictures
    /// it is how many were taken a second, and nothing else tells their times.
    pub filmed_at: Option<f64>,
    /// Which frames are used. Without it, all of them.
    pub range: Option<ClipRange>,
    /// Where `t` is zero for every object, in seconds of the file from its first
    /// frame, if the user has chosen that. Otherwise [`Project::zero`] says.
    #[serde(default)]
    pub time_origin: Option<f64>,
    pub calibration: Calibration,
    /// How many points each speed and acceleration is worked out from.
    pub window: usize,
    #[serde(deserialize_with = "check::objects")]
    pub objects: Vec<TrackedObject>,
    /// What the user wrote about single frames. A note is about the moment and not about an
    /// object, so it stays when a point goes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes: BTreeMap<usize, Note>,
    /// How to take the motion of the camera out, if the user said that it moved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<CameraMoves>,
    /// What each tool keeps, by its key.
    #[serde(default, with = "room", skip_serializing_if = "Parts::is_empty")]
    pub tools: Parts,
}

/// What identifies the video. Only its name is kept, so a project that is passed
/// on does not say where it came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub frames: usize,
    /// Mean frames a second in the file, or 0 if that cannot be told.
    pub rate: f64,
}

/// Every `step`-th frame from `start` to `end`, counting frames from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClipRange {
    pub start: usize,
    pub end: usize,
    pub step: NonZeroUsize,
}

/// Where time and the axes count from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zero {
    /// In seconds of the file from its first frame.
    pub time: f64,
    /// In pixels.
    pub place: Point,
}

/// One thing being measured.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TrackedObject {
    pub name: String,
    /// In kilograms.
    pub mass: Option<Measured>,
    /// Where it is, by frame.
    pub marks: BTreeMap<usize, Mark>,
    /// Frames that were searched without finding it.
    #[serde(default)]
    pub missed: BTreeSet<usize>,
    /// Frames whose marks are kept but not used.
    #[serde(default)]
    pub left_out: BTreeSet<usize>,
    /// Frames where following may have been wrong and nobody has looked. Some have no
    /// place, or one put by hand, so ask [`Project::to_check`].
    #[serde(default)]
    pub to_check: BTreeSet<usize>,
    /// Frames whose places were moved by one amount together with others. They count as put
    /// by hand, but nobody has looked at each, so any that were to check still are.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub moved_together: BTreeSet<usize>,
    /// It moves fast for its size between frames, so whole runs are to check and not only
    /// the places near where it was lost. See [`TrackedObject::reason`].
    #[serde(default)]
    pub hard_to_follow: bool,
    /// Following lost it near places that are to check. `missed` does not tell, as those
    /// frames may have been clicked or marked since.
    #[serde(default)]
    pub was_lost: bool,
    /// The circle may have slid along it, from the first place to check in some run.
    #[serde(default)]
    pub may_have_slid: bool,
    /// The rectangles that were followed instead of circles, by frame. Some are left from
    /// places that have changed since, so ask [`TrackedObject::block`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub blocks: BTreeMap<usize, Block>,
    /// Where the user said that it bounced or was knocked, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bounces: Vec<Bounce>,
    pub fit: Option<FitChoice>,
}

/// An object in one frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    /// Seconds from the first frame of the video, as the file tells it.
    pub time: f64,
    pub pixel: Point,
    /// Zero for the frame that was clicked. That place is what the rest of its run
    /// is measured against, so tracking gives it no error of its own.
    pub cov: Cov2,
    pub radius: f64,
    /// Marks followed from the same click share a number, and share the error of
    /// that click. `None` for a place put by hand.
    pub run: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Axis {
    X,
    Y,
}

/// A curve to fit to a position, over all points or between two times.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FitChoice {
    pub axis: Axis,
    pub model: Model,
    /// In seconds of the file from its first frame, so that moving the time origin
    /// does not change which points are used. While none of those is in use, the curve is
    /// fitted to all points that are.
    pub between: Option<(f64, f64)>,
}

impl Mark {
    /// A place put by hand. The error is the least it can be. What is worked out from it
    /// takes [`Calibration::click_error`], which depends on the size of the picture.
    pub fn by_hand(time: f64, pixel: Point, radius: f64) -> Self {
        Self {
            time,
            pixel,
            cov: Cov2::round(CLICK_SIGMA),
            radius,
            run: None,
        }
    }

    /// Whether a run was followed from here.
    pub fn is_click(&self) -> bool {
        self.run.is_some() && self.cov == Cov2::default()
    }
}

impl TrackedObject {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// The rectangle that was followed in a frame. `None` if it was the circle of the mark
    /// there, or the place was put by hand.
    pub fn block(&self, frame: usize) -> Option<&Block> {
        self.marks.get(&frame)?.run?;
        self.blocks.get(&frame)
    }

    pub(crate) fn outline(&mut self, frame: usize, block: Option<Block>) {
        match block {
            Some(block) => self.blocks.insert(frame, block),
            None => self.blocks.remove(&frame),
        };
    }

    /// A number for a new run that no mark has.
    pub fn next_run(&self) -> u32 {
        let used: BTreeSet<u32> = self.marks.values().filter_map(|m| m.run).collect();
        (0..u32::MAX)
            .find(|n| !used.contains(n))
            .unwrap_or(u32::MAX)
    }
}

impl ClipRange {
    pub fn uses(&self, frame: usize) -> bool {
        (self.start..=self.end).contains(&frame) && (frame - self.start) % self.step == 0
    }
}

impl Clip {
    pub fn of(video: &Video) -> Self {
        let name = video.path.file_name().unwrap_or_default();
        Self {
            // A file can have a name that a project refuses. Then the program asks
            // where the video is, which is better than work that cannot be saved.
            name: check::cleaned(&name.to_string_lossy()),
            width: video.width,
            height: video.height,
            frames: video.frame_count(),
            rate: Some(video.rate())
                .filter(|rate| check::RATES.contains(rate))
                .unwrap_or(0.0),
        }
    }

    /// Phones reuse names such as `IMG_0001`, so a name alone proves nothing.
    pub fn check(&self, video: &Video) -> Result<(), ProjectError> {
        let found = Self::of(video);
        let shape = |c: &Self| (c.width, c.height, c.frames);
        // Allows for programs that round the times in a file differently.
        let same_rate = (self.rate - found.rate).abs() <= 1e-3 * found.rate;
        if shape(self) == shape(&found) && same_rate {
            Ok(())
        } else {
            Err(ProjectError::OtherVideo {
                wanted: self.to_string(),
                found: found.to_string(),
            })
        }
    }
}

impl fmt::Display for Clip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = if self.frames == 1 { "" } else { "s" };
        write!(
            f,
            "{} ({} x {} pixels, {} frame{s}",
            self.name, self.width, self.height, self.frames
        )?;
        // Not for pictures, nor for a file that does not tell.
        if self.rate > 0.0 {
            let rate = (100.0 * self.rate).round() / 100.0;
            write!(f, ", {rate} frames a second")?;
        }
        f.write_str(")")
    }
}

impl Project {
    pub fn new(clip: Clip) -> Self {
        Self {
            calibration: Calibration::pixels(clip.width, clip.height),
            clip,
            pictures: None,
            filmed_at: None,
            range: None,
            time_origin: None,
            window: DEFAULT_WINDOW,
            objects: Vec::new(),
            notes: BTreeMap::new(),
            camera: None,
            tools: BTreeMap::new(),
        }
    }

    /// For a clip that has just been opened.
    pub fn of(video: &Video) -> Self {
        Self {
            pictures: video.numbered().cloned(),
            ..Self::new(Clip::of(video))
        }
    }

    /// Whether anything tells when each frame was. Pictures do not, until the user has said
    /// how many were taken a second. One alone never does. An error says what is missing.
    pub fn has_times(&self) -> Result<(), CalibrationError> {
        match self.pictures {
            Some(_) if self.clip.frames == 1 => Err(CalibrationError::OnePicture),
            Some(_) if self.filmed_at.is_none() => Err(CalibrationError::NoTimes),
            _ => Ok(()),
        }
    }

    /// Frames in each second of the file. Pictures have no file of theirs to say it.
    fn rate(&self) -> f64 {
        match self.pictures {
            Some(_) => PICTURE_RATE,
            None => self.clip.rate,
        }
    }

    /// Seconds of real time for each second of the file. See [`Project::has_times`].
    pub fn time_scale(&self) -> f64 {
        let rate = self.rate();
        match self.filmed_at {
            Some(filmed) if filmed > 0.0 && rate > 0.0 => rate / filmed,
            _ => 1.0,
        }
    }

    /// This many seconds of real time in words, with decimals enough to tell a frame from
    /// the next, in the unit that was chosen.
    pub fn time_in_words(&self, time: f64) -> String {
        let step = self.time_scale() / self.rate();
        let digits = (1.0 - step.log10().floor()).clamp(3.0, 6.0) as usize;
        let text = notation::seconds(time, digits);
        match text.strip_prefix('-') {
            // Nought has no sign.
            Some(rest) if !rest.contains(|c| matches!(c, '1'..='9')) => rest.into(),
            Some(rest) => format!("−{rest}"),
            None => text,
        }
    }

    /// The zero in use. That is the earliest mark of the first object that has any in
    /// the part of the video that is used, so that a throw starts from nothing, except
    /// for what the user has placed. It is worked out each time, so it cannot depend on
    /// the order in which marks were made.
    ///
    /// Nothing done to a later object moves it, and one seen before the first has
    /// negative times. No file holds it, so older ones are measured this way too. A mark
    /// that is left out still counts, or leaving out one point would change the numbers
    /// of all the others. Without any marks it is the start of the video and the bottom
    /// left corner.
    /// If the camera moved, places in frames where its motion is not known do not count, as the
    /// table has none of them.
    pub fn zero(&self) -> Zero {
        self.zero_with(self.steady().ok().flatten().as_deref())
    }

    /// The same for somebody who knows how the camera moved.
    pub fn zero_with(&self, steady: Option<&Steady>) -> Zero {
        let first = self.zero_mark(steady).map(|(_, _, mark)| mark);
        let corner = Point::new(0.0, self.clip.height as f64);
        Zero {
            time: (self.time_origin).unwrap_or(first.map_or(0.0, |mark| mark.time)),
            place: (self.calibration.origin).unwrap_or(first.map_or(corner, |mark| mark.pixel)),
        }
    }

    /// The frame of the point that [`Project::zero`] is at, unless the user has placed it.
    pub fn zero_frame(&self, steady: Option<&Steady>) -> Option<usize> {
        let first = self
            .zero_mark(steady)
            .filter(|_| self.calibration.origin.is_none());
        first.map(|(_, frame, _)| frame)
    }

    /// The mark that [`Project::zero`] goes by if the camera stood still, with its object and
    /// frame.
    pub(crate) fn first_mark(&self) -> Option<(&TrackedObject, usize, &Mark)> {
        self.zero_mark(None)
    }

    pub(crate) fn zero_mark(
        &self,
        steady: Option<&Steady>,
    ) -> Option<(&TrackedObject, usize, &Mark)> {
        let is_used = |frame: usize| self.range.is_none_or(|range| range.uses(frame));
        self.objects.iter().find_map(|object| {
            let mut marks = object.marks.iter();
            // Past the horizon of a tilted plane a mark is no place to count from.
            let is_seen = |frame: usize, mark: &Mark| {
                let place = match steady {
                    Some(steady) => {
                        let placed = steady.place(frame, mark.pixel, Cov2::default());
                        placed.map(|placed| placed.pixel)
                    }
                    None => Some(mark.pixel),
                };
                place.is_some_and(|place| self.calibration.shows(place))
            };
            let mut used = marks.by_ref().filter(|(frame, _)| is_used(**frame));
            let (frame, mark) = used.find(|(frame, mark)| is_seen(**frame, mark))?;
            Some((object, *frame, mark))
        })
    }

    /// From pixels to real units, counting from [`Project::zero`]. If the camera moved, no one
    /// mapping is right for all frames; [`Project::analyse`] takes that out.
    pub fn mapping(&self) -> Result<Mapping, CalibrationError> {
        if self.moving_camera().is_some() {
            return Err(CalibrationError::CameraMoves);
        }
        self.mapping_there()
    }

    /// The same for the frame that the scale and the axes were set in, however the camera moved.
    fn mapping_there(&self) -> Result<Mapping, CalibrationError> {
        let origin = self.calibration.origin;
        if origin.is_some_and(|origin| !self.calibration.can_count_from(origin)) {
            // A rectangle that is wrong in itself is the first thing to tell.
            self.calibration.mapping(Point::default())?;
            return Err(CalibrationError::ZeroUnseen);
        }
        self.calibration.mapping(self.zero().place)
    }

    /// Which ways the axes point in the picture, from zero, each one pixel long. They run
    /// along the bottom of a rectangle that corrects a tilted camera. If the camera moved, that is
    /// in the frame that they were set in.
    pub fn axes(&self) -> [Point; 2] {
        // Angles go anticlockwise and the picture's y goes down.
        let (sin, cos) = self.calibration.angle.sin_cos();
        let flat = [Point::new(cos, -sin), Point::new(-sin, -cos)];
        if self.calibration.scale.is_none() && self.calibration.lens.bulge == 0.0 {
            return flat;
        }
        let axes = self.mapping_there().map(|m| m.axes_at(self.zero().place));
        let is_finite = |axes: &[Point; 2]| axes.iter().all(|way| way.is_finite());
        axes.ok().filter(is_finite).unwrap_or(flat)
    }

    /// Mark an object, given by its place in `objects`. That settles any doubt about the
    /// frame.
    pub fn put(&mut self, object: usize, frame: usize, mark: Mark) {
        let object = &mut self.objects[object];
        object.missed.remove(&frame);
        object.moved_together.remove(&frame);
        // A place put by hand needs no checking, but the rest of a run still has to know
        // that the object was missed there.
        if mark.run.is_some() {
            object.to_check.remove(&frame);
        }
        object.marks.insert(frame, mark);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(time: f64, run: Option<u32>) -> Mark {
        Mark {
            run,
            ..Mark::by_hand(time, Point::new(10.0, 10.0), 5.0)
        }
    }

    fn project() -> Project {
        let clip = Clip {
            name: "a.mp4".into(),
            width: 640,
            height: 480,
            frames: 100,
            rate: 30.0,
        };
        Project {
            objects: vec![TrackedObject::new("A"), TrackedObject::new("B")],
            ..Project::new(clip)
        }
    }

    #[test]
    fn a_time_in_words_tells_a_frame_from_the_next() {
        let mut project = project();
        let mut told = |rate: f64, time: f64| {
            project.clip.rate = rate;
            project.time_in_words(time)
        };
        assert_eq!(told(30.0, 1.25), "1.250 s");
        assert_eq!(told(30.0, -0.0001), "0.000 s");
        assert_eq!(told(30.0, -0.0006), "−0.001 s");
        assert_eq!(told(240.0, 1.0 / 240.0), "0.0042 s");
        assert_eq!(told(0.0, 1.0), "1.000 s");
    }

    #[test]
    fn zero_is_the_earliest_mark_of_the_first_object_that_has_any() {
        let mut project = project();
        let at = |time: f64, x: f64| Mark {
            pixel: Point::new(x, 10.0),
            ..mark(time, None)
        };
        let zero = |time: f64, x: f64, y: f64| Zero {
            time,
            place: Point::new(x, y),
        };
        assert_eq!(project.zero(), zero(0.0, 0.0, 480.0));
        project.put(1, 30, at(1.0, 1.0));
        assert_eq!(project.zero(), zero(1.0, 1.0, 10.0));
        project.put(0, 15, at(0.5, 2.0));
        assert_eq!(project.zero(), zero(0.5, 2.0, 10.0));
        project.put(1, 12, at(0.4, 3.0));
        assert_eq!(project.zero(), zero(0.5, 2.0, 10.0));
        project.put(0, 20, at(0.7, 4.0));
        assert_eq!(project.zero(), zero(0.5, 2.0, 10.0));
        project.objects[0].marks.clear();
        assert_eq!(project.zero(), zero(0.4, 3.0, 10.0));
        project.calibration.origin = Some(Point::new(7.0, 8.0));
        assert_eq!(project.zero(), zero(0.4, 7.0, 8.0));
        project.time_origin = Some(2.0);
        assert_eq!(project.zero(), zero(2.0, 7.0, 8.0));
    }

    #[test]
    fn a_mark_takes_its_frame_off_the_missed_list() {
        let mut project = project();
        project.objects[0].missed = [3, 4].into();
        project.put(0, 3, mark(0.1, None));
        assert_eq!(project.objects[0].missed, [4].into());
    }

    #[test]
    fn a_new_run_never_takes_a_number_in_use() {
        let mut object = TrackedObject::new("A");
        assert_eq!(object.next_run(), 0);
        for (frame, run) in [None, Some(0), Some(1), Some(3), Some(u32::MAX)]
            .into_iter()
            .enumerate()
        {
            object.marks.insert(frame, mark(frame as f64, run));
        }
        assert_eq!(object.next_run(), 2);
    }

    #[test]
    fn a_range_uses_every_nth_frame() {
        let range = ClipRange {
            start: 4,
            end: 10,
            step: NonZeroUsize::new(3).unwrap(),
        };
        let used: Vec<usize> = (0..20).filter(|f| range.uses(*f)).collect();
        assert_eq!(used, [4, 7, 10]);
    }

    #[test]
    fn slow_motion_stretches_time() {
        let mut project = project();
        assert_eq!(project.time_scale(), 1.0);
        project.filmed_at = Some(240.0);
        assert_eq!(project.time_scale(), 0.125);
    }
}
