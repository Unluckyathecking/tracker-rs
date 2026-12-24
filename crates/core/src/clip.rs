//! Which frames of a clip are used.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Every `step`-th frame from `start` to `end`, counting frames from 0.
///
/// The end frame is used only when the steps land on it; see
/// [`last_used`](Self::last_used).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Unchecked")]
pub struct ClipRange {
    start: usize,
    end: usize,
    step: usize,
}

/// As read from a file, before the checks.
#[derive(Deserialize)]
struct Unchecked {
    start: usize,
    end: usize,
    step: usize,
}

impl TryFrom<Unchecked> for ClipRange {
    type Error = ClipError;

    fn try_from(u: Unchecked) -> Result<Self, ClipError> {
        Self::new(u.start, u.end, u.step)
    }
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum ClipError {
    #[error("The start frame must not come after the end frame.")]
    Backwards,
    #[error("The step must be at least 1 frame.")]
    NoStep,
    #[error("The video has no frames.")]
    NoFrames,
    #[error("No video has that many frames. Choose an earlier end frame.")]
    TooMany,
    #[error("The last frame of this video is {last}. Choose an end frame no later than that.")]
    PastEnd { last: usize },
}

impl ClipRange {
    pub fn new(start: usize, end: usize, step: usize) -> Result<Self, ClipError> {
        if step == 0 {
            return Err(ClipError::NoStep);
        }
        if start > end {
            return Err(ClipError::Backwards);
        }
        // The count is one more than this, and has to fit in a number too.
        if (end - start) / step == usize::MAX {
            return Err(ClipError::TooMany);
        }
        Ok(Self { start, end, step })
    }

    /// Every frame of a video of `count` frames.
    pub fn whole(count: usize) -> Result<Self, ClipError> {
        let last = count.checked_sub(1).ok_or(ClipError::NoFrames)?;
        Self::new(0, last, 1)
    }

    /// The same range, if a video of `count` frames holds all of it.
    pub fn within(self, count: usize) -> Result<Self, ClipError> {
        let last = count.checked_sub(1).ok_or(ClipError::NoFrames)?;
        if self.end > last {
            return Err(ClipError::PastEnd { last });
        }
        Ok(self)
    }

    pub fn start(self) -> usize {
        self.start
    }

    pub fn end(self) -> usize {
        self.end
    }

    pub fn step(self) -> usize {
        self.step
    }

    /// The frames used, in order.
    pub fn frames(self) -> impl Iterator<Item = usize> {
        (self.start..=self.end).step_by(self.step)
    }

    /// How many frames are used. Never zero.
    pub fn count(self) -> usize {
        (self.end - self.start) / self.step + 1
    }

    /// The last frame used, which comes before the end frame when the steps do
    /// not land on it.
    pub fn last_used(self) -> usize {
        self.start + (self.count() - 1) * self.step
    }

    pub fn uses(self, frame: usize) -> bool {
        (self.start..=self.end).contains(&frame) && (frame - self.start).is_multiple_of(self.step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(start: usize, end: usize, step: usize) -> Vec<usize> {
        ClipRange::new(start, end, step).unwrap().frames().collect()
    }

    #[test]
    fn frames_are_listed_from_the_start_in_steps() {
        assert_eq!(listed(2, 8, 3), [2, 5, 8]);
        assert_eq!(listed(2, 9, 3), [2, 5, 8]);
        assert_eq!(listed(4, 4, 7), [4]);
        assert_eq!(
            ClipRange::whole(3).unwrap().frames().collect::<Vec<_>>(),
            [0, 1, 2]
        );
    }

    #[test]
    fn the_count_and_membership_agree_with_the_list() {
        for (start, end, step) in [(0, 0, 1), (3, 40, 1), (3, 40, 6), (3, 39, 6), (5, 9, 100)] {
            let range = ClipRange::new(start, end, step).unwrap();
            let frames: Vec<usize> = range.frames().collect();
            assert_eq!(range.count(), frames.len());
            assert_eq!(range.last_used(), *frames.last().unwrap());
            for frame in 0..50 {
                assert_eq!(range.uses(frame), frames.contains(&frame));
            }
        }
        let huge = ClipRange::new(0, usize::MAX, usize::MAX).unwrap();
        assert_eq!(huge.last_used(), usize::MAX);
    }

    #[test]
    fn impossible_ranges_are_refused() {
        assert_eq!(ClipRange::new(5, 4, 1), Err(ClipError::Backwards));
        assert_eq!(ClipRange::new(0, 4, 0), Err(ClipError::NoStep));
        assert_eq!(ClipRange::whole(0), Err(ClipError::NoFrames));
        assert_eq!(ClipRange::new(0, usize::MAX, 1), Err(ClipError::TooMany));
        let longest = ClipRange::new(1, usize::MAX, 1).unwrap();
        assert_eq!(longest.count(), usize::MAX);
        let range = ClipRange::new(0, 10, 1).unwrap();
        assert_eq!(range.within(11), Ok(range));
        assert_eq!(range.within(10), Err(ClipError::PastEnd { last: 9 }));
        assert_eq!(range.within(0), Err(ClipError::NoFrames));
    }

    #[test]
    fn a_file_cannot_bring_in_an_impossible_range() {
        let range = ClipRange::new(3, 40, 6).unwrap();
        let text = serde_json::to_string(&range).unwrap();
        assert_eq!(serde_json::from_str::<ClipRange>(&text).unwrap(), range);
        for bad in [
            r#"{"start":3,"end":40,"step":0}"#,
            r#"{"start":41,"end":40,"step":1}"#,
        ] {
            assert!(serde_json::from_str::<ClipRange>(bad).is_err());
        }
        let endless = format!(r#"{{"start":0,"end":{},"step":1}}"#, usize::MAX);
        assert!(serde_json::from_str::<ClipRange>(&endless).is_err());
    }
}
