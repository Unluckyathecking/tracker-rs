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
        self.stop_asking();
        let part = self.part_to_begin_at(frame);
        if part.is_none() && frame != self.nearest_used(frame) {
            // A mark in a frame that is not used would not reach the graph.
            self.show_nearest_used(frame);
            return;
        }
        let at = self.inside(at);
        let is_checking = self.to_check().contains(&frame);
        self.edit_mark(frame, at, part);
        self.trouble = None;
        self.found_nothing = false;
        self.tool = Some(Tool::Mark);
        self.marking = true;
        self.step = Step::Graph;
        if !(is_checking && self.check_after(frame)) {
            self.move_on_from(frame);
        }
    }

    /// Mark by hand from here on. The circle that lost the object at once was on show and
    /// chosen, so its middle is a place put by hand, and no click is lost.
    pub fn mark_by_hand(&mut self) {
        let lost = self.circle().filter(|_| self.was_lost_at_once());
        let frame = self.frame;
        self.use_tool(Some(Tool::Mark));
        if let Some((middle, _)) = lost {
            self.mark(frame, middle);
        }
    }

    fn edit_mark(&mut self, frame: usize, at: Point, part: Option<ClipRange>) {
        let (object, time) = (self.object, self.clip.time(frame));
        let radius = self.radius_near(frame);
        self.edit(MARK, |p| {
            p.range = part.or(p.range);
            p.put(object, frame, Mark::by_hand(time, at, radius));
        });
    }

    /// The size for a mark in this frame.
    pub(super) fn radius_near(&self, frame: usize) -> f64 {
        let marks = &self.object().marks;
        let near = marks.range(..=frame).next_back();
        let near = near.or_else(|| marks.range(frame..).next());
        near.map_or(USUAL_RADIUS, |(_, m)| m.radius)
    }

    /// Go on to the next frame to mark, leaving this one as it is.
    pub fn skip(&mut self) {
        self.pause();
        self.move_on_from(self.frame);
    }

    /// Go back to the mark before this frame, to look at it or put it again.
    pub fn back(&mut self) {
        self.pause();
        let mut before = self.object().marks.range(..self.frame);
        let frame = before.rfind(|(frame, _)| self.uses(**frame)).map_or_else(
            || self.nearest_used(self.frame.saturating_sub(self.frames_a_click())),
            |(frame, _)| *frame,
        );
        self.show(frame);
    }

    /// Move the mark in this frame a little, or else the one before it, and show it.
    /// Moving a place settles whether it is right, so one that is to be checked has to
    /// be on show first.
    pub fn nudge(&mut self, by: Point) {
        if !self.is_settled() {
            return;
        }
        let mut before = self.object().marks.range(..=self.frame);
        // One between two steps is not on the graph, and would move unseen.
        let last = before.rfind(|(frame, _)| self.uses(**frame));
        let Some((frame, mark)) = last.map(|(frame, mark)| (*frame, *mark)) else {
            return;
        };
        self.pause();
        let unseen = frame != self.frame;
        self.show(frame);
        if unseen && self.project().to_check(self.object).contains(&frame) {
            return;
        }
        let (object, to) = (self.object, self.inside(mark.pixel + by));
        self.adjust(MOVE, |p| {
            p.put(object, frame, Mark::by_hand(mark.time, to, mark.radius));
        });
    }

    /// Take away the mark in the frame asked for.
    pub fn remove_point(&mut self) {
        let (object, frame) = (self.object, self.frame);
        if self.is_settled() && self.object().marks.contains_key(&frame) {
            self.edit(REMOVE, |p| {
                p.objects[object].take_away(frame);
                // Or one put here later would not count, and nobody would know why.
                p.objects[object].left_out.remove(&frame);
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
        if self.step_size() > 1 {
            // The user, or the project, has said how far to go on.
            return 1;
        }
        let project = self.project();
        // Somebody took each of them for a reason.
        if project.pictures.is_some() {
            return 1;
        }
        let filmed = project.filmed_at.unwrap_or(project.clip.rate);
        // A clip that does not tell its rate gives 0 here.
        (filmed / MARKS_A_SECOND).round().max(1.0) as usize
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
    pub(super) fn nearest_used(&self, frame: usize) -> usize {
        self.project().range.map_or(frame, |range| {
            let (start, step) = (range.start, step(range));
            let last = (range.end - start) / step;
            let steps = (frame.saturating_sub(start) + step / 2) / step;
            start + steps.min(last) * step
        })
    }

    pub(super) fn show_used(&mut self) {
        self.show_nearest_used(self.frame);
    }

    pub(super) fn show_nearest_used(&mut self, frame: usize) {
        self.show(self.nearest_used(frame));
    }
}

fn step(range: ClipRange) -> usize {
    range.step.get()
}
