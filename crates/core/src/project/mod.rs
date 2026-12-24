//! Everything a user has set and measured for one video.

mod check;
mod file;
mod write;

pub use file::ProjectError;
pub use write::write_whole;

use crate::calibration::{CLICK_SIGMA, Calibration};
use crate::fit::Model;
use crate::geom::{Cov2, Measured, Point};
use crate::kinematics::DEFAULT_WINDOW;
use crate::video::Video;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::NonZeroUsize;

/// One video, how it was filmed, and the objects measured in it.
///
/// A new part of the program gets one field of its own here, optional or marked
/// `#[serde(default)]`, so that files without it still open. Put limits on its
/// numbers and texts in `check.rs`, and raise the version in `file.rs`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub clip: Clip,
    /// Frames a second when filmed, if the file plays back slower than life.
    pub filmed_at: Option<f64>,
    /// Which frames are used. Without it, all of them.
    pub range: Option<ClipRange>,
    /// Where `t` is zero for every object, in seconds of the file from its first
    /// frame. It stays put when marks are added or removed later.
    #[serde(default)]
    pub time_origin: f64,
    pub calibration: Calibration,
    /// How many points each speed and acceleration is worked out from.
    pub window: usize,
    pub objects: Vec<TrackedObject>,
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
    /// does not change which points are used.
    pub between: Option<(f64, f64)>,
}

impl Mark {
    /// A place put by hand.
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
            "{} ({} x {} pixels, {} frame{s}, {} frames a second)",
            self.name,
            self.width,
            self.height,
            self.frames,
            (100.0 * self.rate).round() / 100.0
        )
    }
}

impl Project {
    pub fn new(clip: Clip) -> Self {
        Self {
            calibration: Calibration::pixels(clip.width, clip.height),
            clip,
            filmed_at: None,
            range: None,
            time_origin: 0.0,
            window: DEFAULT_WINDOW,
            objects: Vec::new(),
        }
    }

    /// Seconds of real time for each second of the file.
    pub fn time_scale(&self) -> f64 {
        match self.filmed_at {
            Some(filmed) if filmed > 0.0 && self.clip.rate > 0.0 => self.clip.rate / filmed,
            _ => 1.0,
        }
    }

    /// Mark an object, given by its place in `objects`. The first mark in a project
    /// also sets where time counts from.
    pub fn put(&mut self, object: usize, frame: usize, mark: Mark) {
        if self.objects.iter().all(|o| o.marks.is_empty()) {
            self.time_origin = mark.time;
        }
        let object = &mut self.objects[object];
        object.missed.remove(&frame);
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
    fn time_counts_from_the_first_mark_ever_made_whatever_happens_to_it() {
        let mut project = project();
        project.put(1, 30, mark(1.0, None));
        project.put(0, 15, mark(0.5, None));
        project.put(1, 0, mark(0.0, None));
        assert_eq!(project.time_origin, 1.0);
        project.objects[1].marks.remove(&30);
        project.put(1, 60, mark(2.0, None));
        assert_eq!(project.time_origin, 1.0);
        // Starting over is a new first mark.
        for object in &mut project.objects {
            object.marks.clear();
        }
        project.put(0, 60, mark(2.0, None));
        assert_eq!(project.time_origin, 2.0);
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
