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
        self.pause();
        self.show(frame);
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
                p.objects[object].marks.remove(&frame);
            });
            if !self.is_done(Step::Object) {
                self.step = Step::Object;
            }
        }
    }

    /// The mark nearest to a frame, and how far from it the object may be by then, in
    /// pixels. Nothing if there are too few marks to tell, or if a frame to mark was
    /// left out in between: the object may not have been where it was looked for.
    pub fn near(&self, frame: usize) -> Option<(Point, f64)> {
        let marks = &self.object().marks;
        let mut before = marks.range(..=frame).rev();
        let mut after = marks.range(frame.saturating_add(1)..).peekable();
        let next = after.peek().map(|(_, mark)| mark.pixel);
        let (at, mark) = before.next().or_else(|| after.next())?;
        let away = at.abs_diff(frame);
        if away == 0 {
            return Some((mark.pixel, 0.0));
        }
        let used = self.project().range.map_or(1, step);
        if away > self.every().saturating_mul(used) {
            return None;
        }
        let (other, another) = before.next().or_else(|| after.next())?;
        let speed = mark.pixel.distance(another.pixel) / at.abs_diff(*other) as f64;
        // It may have got to the next mark already.
        let next = next.map_or(0.0, |next| mark.pixel.distance(next));
        Some((mark.pixel, next.max(speed * away as f64)))
    }

    /// Whether marking ended by itself at the frame on show, as there is none after it.
    pub fn has_marked_to_the_end(&self) -> bool {
        self.marking && self.tool.is_none() && self.after(self.frame).is_none()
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
