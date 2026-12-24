//! Marking the object by hand, one click in each frame.

use super::change::{MARK, MOVE, REMOVE};
use super::{Session, Step, Tool};
use tracker_core::geom::Point;
use tracker_core::project::{ClipRange, Mark};

/// Size given to a mark when no other is near.
const USUAL_RADIUS: f64 = 12.0;

/// Marks a second that show a motion well without tiring anyone: a fall of one or
/// two metres takes about half a second, and so 10 to 20 clicks.
const MARKS_A_SECOND: f64 = 25.0;

impl Session {
    /// Put a mark, and move on to the next frame ready for another. A second mark in
    /// a frame takes the place of the first.
    pub(super) fn mark(&mut self, frame: usize, at: Point) {
        self.pause();
        self.halt();
        if frame != self.nearest_used(frame) {
            // A mark in a frame that is not used would not reach the graph.
            self.show(self.nearest_used(frame));
            return;
        }
        let at = self.inside(at);
        self.edit_mark(frame, at);
        self.trouble = None;
        self.found_nothing = false;
        self.tool = Some(Tool::Mark);
        self.marking = true;
        self.step = Step::Graph;
        self.move_on_from(frame);
    }

    fn edit_mark(&mut self, frame: usize, at: Point) {
        let (object, time) = (self.object, self.clip.time(frame));
        let marks = &self.object().marks;
        let near = marks.range(..=frame).next_back();
        let near = near.or_else(|| marks.range(frame..).next());
        let radius = near.map_or(USUAL_RADIUS, |(_, m)| m.radius);
        self.edit(MARK, |p| {
            p.put(object, frame, Mark::by_hand(time, at, radius));
        });
    }

    /// Go on to the next frame to mark, leaving this one as it is.
    pub fn skip(&mut self) {
        self.pause();
        self.move_on_from(self.frame);
    }

    /// Go back to the mark before this frame, to look at it or put it again.
    pub fn back(&mut self) {
        self.pause();
        let before = self.object().marks.range(..self.frame).next_back();
        let frame = before.map_or(self.frame.saturating_sub(self.every()), |(f, _)| *f);
        self.show(frame);
    }

    /// Move the mark in this frame a little, or else the one before it, and show it.
    pub fn nudge(&mut self, by: Point) {
        if !self.is_settled() {
            return;
        }
        let last = self.object().marks.range(..=self.frame).next_back();
        let Some((frame, mark)) = last.map(|(frame, mark)| (*frame, *mark)) else {
            return;
        };
        self.show(frame);
        self.move_point(mark.pixel + by);
    }

    /// Put the mark in the frame asked for somewhere else. It is the user's own from
    /// then on. Call [`Session::settle`] after a drag.
    pub fn move_point(&mut self, to: Point) {
        let (object, frame, to) = (self.object, self.frame, self.inside(to));
        let mark = self.object().marks.get(&frame).copied();
        let Some(mark) = mark.filter(|_| self.is_settled()) else {
            return;
        };
        self.pause();
        // Undoing this should not pick up a tool that was not in use.
        self.marking &= self.tool.is_some();
        self.adjust(MOVE, |p| {
            p.put(object, frame, Mark::by_hand(mark.time, to, mark.radius));
        });
    }

    /// The mark before this frame, if this one has none of its own yet.
    pub fn place_before(&self) -> Option<Point> {
        let marks = &self.object().marks;
        let before = marks.range(..self.frame).next_back();
        let is_free = !marks.contains_key(&self.frame);
        before.filter(|_| is_free).map(|(_, mark)| mark.pixel)
    }

    /// Mark the same place as before, for an object that has not moved.
    pub fn stay(&mut self) {
        if let Some(at) = self.place_before() {
            self.mark(self.frame, at);
        }
    }

    /// Take away the mark in the frame asked for.
    pub fn remove_point(&mut self) {
        let (object, frame) = (self.object, self.frame);
        if self.is_settled() && self.object().marks.contains_key(&frame) {
            self.edit(REMOVE, |p| {
                p.objects[object].marks.remove(&frame);
            });
            if !self.is_done(Step::Object) {
                self.step = Step::Object;
            }
        }
    }

    /// Used frames from one mark to the next.
    pub fn every(&self) -> usize {
        self.every.unwrap_or_else(|| self.suggested_every())
    }

    pub fn set_every(&mut self, frames: usize) {
        self.every = Some(frames.max(1));
    }

    /// Judged by real time, so that a slow-motion clip needs no more clicks.
    fn suggested_every(&self) -> usize {
        let project = self.project();
        let filmed = project.filmed_at.unwrap_or(project.clip.rate);
        let used = filmed / project.range.map_or(1, step) as f64;
        // A clip that does not tell its rate gives 0 here.
        (used / MARKS_A_SECOND).round().max(1.0) as usize
    }

    /// Show the next frame to mark after this one. If there is none, marking is
    /// done.
    pub(super) fn move_on_from(&mut self, frame: usize) {
        match self.after(frame) {
            Some(next) => self.show(next),
            None => {
                self.show(frame);
                self.tool = None;
            }
        }
    }

    fn after(&self, frame: usize) -> Option<usize> {
        let every = self.every();
        let Some(range) = self.project().range else {
            return frame.checked_add(every).filter(|f| *f <= self.clip.last());
        };
        let next = every.checked_mul(step(range))?.checked_add(frame)?;
        range.uses(next).then_some(next)
    }

    /// The frame that is used, closest to this one.
    fn nearest_used(&self, frame: usize) -> usize {
        self.project().range.map_or(frame, |range| {
            let (start, step) = (range.start, step(range));
            let last = (range.end - start) / step;
            let steps = (frame.saturating_sub(start) + step / 2) / step;
            start + steps.min(last) * step
        })
    }

    pub(super) fn show_used(&mut self) {
        self.show(self.nearest_used(self.frame));
    }
}

fn step(range: ClipRange) -> usize {
    range.step.get()
}
