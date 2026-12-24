//! Looking through the places where following may have been wrong.

use super::{Session, Step};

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
        match ask {
            Some(ask) => ask.words,
            None => "Some places near where the object was lost may be wrong. The uncertainty does not allow for that.".into(),
        }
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

    /// The user has looked at these and they are right.
    pub fn confirm(&mut self, frames: &[usize]) {
        // Where a run is still going, more doubt may come.
        if self.is_settled() {
            let object = self.object;
            self.edit("checking places", |p| p.confirm(object, frames));
        }
    }
}
