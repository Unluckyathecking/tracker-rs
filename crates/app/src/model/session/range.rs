//! The part of the clip that is used, and where time counts from.

use super::{End, Session};
use std::num::NonZeroUsize;
use tracker_core::project::ClipRange;

const START: &str = "start of the part used";
const END: &str = "end of the part used";
const WHOLE: &str = "using the whole clip";
const ZERO: &str = "time zero";

impl Session {
    /// The first and last frame of the part used, which is the whole clip until the
    /// user says otherwise. Points outside it are kept, but nothing is worked out
    /// from them.
    pub fn used_part(&self) -> (usize, usize) {
        let last = self.clip.last();
        let range = self.project().range;
        range.map_or((0, last), |range| (range.start, range.end))
    }

    pub fn is_in_part(&self, frame: usize) -> bool {
        let (start, end) = self.used_part();
        (start..=end).contains(&frame)
    }

    /// Whether a point in this frame counts. Projects from elsewhere can use only every
    /// nth frame.
    pub fn uses(&self, frame: usize) -> bool {
        self.project().range.is_none_or(|range| range.uses(frame))
    }

    pub fn points_used(&self) -> usize {
        let frames = self.object().marks.keys();
        frames.filter(|frame| self.uses(**frame)).count()
    }

    pub(super) fn is_mostly_left_out(&self) -> bool {
        self.is_trimmed() && 2 * self.points_used() < self.object().marks.len()
    }

    /// Whether some of the clip is left out at an end.
    pub fn is_trimmed(&self) -> bool {
        let (start, end) = self.used_part();
        start >= self.every_nth().get() || end < self.clip.last()
    }

    /// Bring an end to this frame, or as near as it can go, and show it. It joins the
    /// movements before it as one change until [`Self::settle`].
    pub fn move_part(&mut self, which: End, frame: usize) {
        if !self.is_settled() {
            return;
        }
        let (start, end) = self.used_part();
        let frame = match which {
            End::First => self.use_part(START, frame.min(end), end).0,
            End::Second => self.use_part(END, start, frame.max(start)).1,
        };
        self.pause();
        // Not with `show`, which would make each frame passed a change of its own.
        if frame != self.frame {
            self.frame = frame;
            self.leave_frame();
        }
        self.resizing = None;
    }

    /// The same, this many frames on or back.
    pub fn step_part(&mut self, which: End, frames: isize) {
        let (start, end) = self.used_part();
        let now = match which {
            End::First => start,
            End::Second => end,
        };
        let step = self.every_nth().get() as isize;
        let to = now.saturating_add_signed(frames.saturating_mul(step));
        self.move_part(which, to);
    }

    /// Leave out what comes before the frame on show.
    pub fn start_here(&mut self) {
        let end = self.used_part().1;
        let end = if self.frame > end {
            self.clip.last()
        } else {
            end
        };
        self.use_part_at_once(START, self.frame, end);
    }

    /// Leave out what comes after the frame on show.
    pub fn end_here(&mut self) {
        let start = self.used_part().0;
        let start = if self.frame < start { 0 } else { start };
        self.use_part_at_once(END, start, self.frame);
    }

    pub fn use_whole_clip(&mut self) {
        self.use_part_at_once(WHOLE, 0, self.clip.last());
    }

    fn use_part_at_once(&mut self, label: &'static str, start: usize, end: usize) {
        if self.is_settled() {
            self.pause();
            self.settle();
            self.use_part(label, start, end);
            self.settle();
        }
    }

    /// Returns the part as it is now.
    fn use_part(&mut self, label: &'static str, start: usize, end: usize) -> (usize, usize) {
        let step = self.every_nth();
        let end = end.min(self.clip.last());
        // Where only every nth frame is used, they stay the same ones. Otherwise every
        // point would drop out.
        let first = self.used_part().0 % step.get();
        let past = start.saturating_sub(first) % step.get();
        let start = start.max(first) - past;
        let end = end.max(start);
        let is_all = step == NonZeroUsize::MIN && (start, end) == (0, self.clip.last());
        let range = (!is_all).then_some(ClipRange { start, end, step });
        if range != self.project().range {
            self.adjust(label, |p| p.range = range);
        }
        self.used_part()
    }

    /// Projects from elsewhere can use only every nth frame.
    fn every_nth(&self) -> NonZeroUsize {
        let range = self.project().range;
        range.map_or(NonZeroUsize::MIN, |range| range.step)
    }

    /// Count time from the frame on show.
    pub fn time_zero_here(&mut self) {
        self.count_from(Some(self.clip.time(self.frame)));
    }

    /// Count time from the first point again.
    pub fn time_zero_at_first_point(&mut self) {
        self.count_from(None);
    }

    fn count_from(&mut self, time: Option<f64>) {
        if self.is_settled() {
            self.pause();
            self.edit(ZERO, |p| p.time_origin = time);
        }
    }

    /// Whether the user has said where time counts from.
    pub fn has_own_time_zero(&self) -> bool {
        self.project().time_origin.is_some()
    }

    /// The frame that the user made time zero, if it is one of this clip.
    pub fn time_zero_frame(&self) -> Option<usize> {
        let zero = self.project().time_origin?;
        let frame = self.clip.times.partition_point(|time| *time < zero);
        (zero >= 0.0 && frame <= self.clip.last()).then_some(frame)
    }
}
