//! Looking through the places where following may have been wrong.

use super::{Session, Step, Tool};

impl Session {
    /// Frames whose places may be wrong and nobody has looked at. Others may be wrong
    /// too, so nothing may say that those are right.
    pub fn to_check(&self) -> Vec<usize> {
        self.project().to_check(self.object)
    }

    /// The frame on show, if its place is one of them.
    pub fn place_to_judge(&self) -> Option<usize> {
        self.to_check().contains(&self.frame).then_some(self.frame)
    }

    /// Whether the user can look through them now. A click that has just led nowhere has to be
    /// put right first, and there is no room to ask for both.
    pub fn can_check(&self) -> bool {
        let is_free = self.is_settled() && self.in_hand().is_none();
        is_free && self.step == Step::Graph && !self.was_lost_at_once()
    }

    /// What to say about them, given the frame on show.
    pub fn about_to_check(&self) -> String {
        if self.to_check().contains(&self.frame) {
            return "Is the ring on the middle of the object? If not, move it or remove it.".into();
        }
        let stopped = self.trouble().filter(|_| self.has_stopped());
        let ask = stopped.and_then(|at| self.project().check_before(self.object, at.frame));
        match (ask, self.object().reason().of_run()) {
            (Some(ask), _) => ask.words,
            (None, Some(words)) => words.into(),
            (None, None) => "Some places near where the object was lost may be wrong. The uncertainty does not allow for that.".into(),
        }
    }

    /// Whether there is nothing worse to say of them than that the object moved fast.
    pub fn is_check_advice(&self) -> bool {
        self.object().reason().is_advice()
    }

    /// Show the next one after a frame, or else the first. Returns whether there is one.
    pub fn check_after(&mut self, frame: usize) -> bool {
        let all = self.to_check();
        let next = all.iter().find(|next| **next > frame).or(all.first());
        if let Some(next) = next {
            self.pause();
            self.show(*next);
        }
        next.is_some()
    }

    /// The user has looked at the place on show and it is right. There is no way to say so
    /// of several at once, as nobody would have looked at them.
    pub fn confirm(&mut self) {
        let (object, frame) = (self.object, self.frame);
        // Where a run is still going, more doubt may come.
        if self.is_settled() && self.to_check().contains(&frame) {
            self.edit("checking places", |p| p.confirm(object, &[frame]));
        }
    }

    /// Take away the place on show and those still to check after it, and be ready to mark
    /// the object there by hand. In any other frame nobody has said which are wrong.
    pub fn mark_to_check(&mut self) {
        let mut wrong = self.to_check();
        if !self.is_settled() || !wrong.contains(&self.frame) {
            return;
        }
        wrong.retain(|frame| *frame >= self.frame);
        let object = self.object;
        self.edit("removing places to check", |p| {
            for frame in &wrong {
                p.objects[object].marks.remove(frame);
            }
        });
        self.click_again(Tool::Mark);
    }
}
