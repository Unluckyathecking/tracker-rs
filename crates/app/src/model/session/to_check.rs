//! Looking through the places where following may have been wrong.

use super::{Session, Step, Tool};
use tracker_core::project::Checks;

impl Session {
    /// Frames whose places may be wrong and nobody has looked at. Others may be wrong
    /// too, so nothing may say that those are right.
    pub fn to_check(&self) -> Vec<usize> {
        self.project().to_check(self.object)
    }

    /// Whether the user can look through them now.
    pub fn can_check(&self) -> bool {
        self.is_settled() && self.step == Step::Graph && self.in_hand().is_none()
    }

    /// What to say about them, given the frame on show.
    pub fn about_to_check(&self) -> String {
        if self.to_check().contains(&self.frame) {
            let ask = "Is the ring on the middle of the object? If not, move it or remove it.";
            let more = self.look_at().len();
            return match more {
                _ if !self.was_wrong => ask.into(),
                1 => format!("One place was wrong, so another may be. {ask}"),
                _ => format!("One place was wrong, so more may be. Look at {more} more. {ask}"),
            };
        }
        if let Some(told) = self.checks().0.told() {
            return told;
        }
        let stopped = self.trouble.filter(|_| self.has_stopped());
        let ask = stopped.and_then(|at| self.project().check_before(self.object, at.frame));
        match (ask, self.checks().0.run_words()) {
            (Some(ask), _) => ask.words,
            (None, Some(words)) => words,
            (None, None) => "Some places near where the object was lost may be wrong. The uncertainty does not allow for that.".into(),
        }
    }

    /// The doubtful places that the curve uses, and the frames of those left to check.
    pub(super) fn curve_checks(&self) -> Option<(Checks, Vec<usize>)> {
        let (choice, analysis) = (self.curve_chosen()?, self.analysis());
        Some((analysis.checks(choice), analysis.to_check(choice)))
    }

    /// What the curve does not use says nothing about it, so its own places come first.
    fn checks(&self) -> (Checks, Vec<usize>) {
        let of_curve = self.curve_checks().filter(|(checks, _)| checks.left > 0);
        of_curve.unwrap_or_else(|| (self.project().checks(self.object), self.to_check()))
    }

    /// The ones to look at before the others.
    pub fn look_at(&self) -> Vec<usize> {
        let (checks, left) = self.checks();
        self.object().look_at(checks, left)
    }

    /// Whether what there is to say of them is no warning.
    pub fn is_check_advice(&self) -> bool {
        self.checks().0.is_advice()
    }

    /// Show the next one after a frame, or else the first. Returns whether there is one.
    pub fn check_after(&mut self, frame: usize) -> bool {
        let all = self.look_at();
        let next = all.iter().find(|next| **next > frame).or(all.first());
        if let Some(next) = next {
            self.pause();
            self.show(*next);
        }
        next.is_some()
    }

    /// The user has looked at the place on show and it is right. There is no way to say so
    /// of several at once, as nobody would have looked at them. The next one comes up until
    /// enough were right.
    pub fn confirm(&mut self) {
        let (object, frame) = (self.object, self.frame);
        // Where a run is still going, more doubt may come.
        if !self.is_settled() || !self.to_check().contains(&frame) {
            return;
        }
        let were_enough = self.checks().0.are_enough();
        self.edit("checking places", |p| p.confirm(object, &[frame]));
        self.was_wrong = false;
        if were_enough || !self.checks().0.are_enough() {
            self.check_after(frame);
        }
    }

    /// Take away the places still to check, from the one on show or else the first, and be
    /// ready to mark the object there by hand.
    pub fn mark_to_check(&mut self) {
        let mut wrong = self.to_check();
        if !self.is_settled() || wrong.is_empty() {
            return;
        }
        if wrong.contains(&self.frame) {
            wrong.retain(|frame| *frame >= self.frame);
        }
        let object = self.object;
        self.edit("removing places to check", |p| p.remove(object, &wrong));
        self.show(wrong[0]);
        self.click_again(Tool::Mark);
    }
}
