//! Changing the project, and undoing it.

use super::camera::SET_RECTANGLE;
use super::{Session, Step, Tool};
use std::collections::BTreeMap;
use tracker_core::project::{Mark, Project};

type Marks = BTreeMap<usize, Mark>;

// Labels of changes that undo needs to tell apart.
pub(super) const SET_LENGTH: &str = "known length";
pub(super) const SET_MARKS: &str = "marks along a ruler";
pub(super) const MARK: &str = "point put by hand";
pub(super) const MOVE: &str = "moving a point";
pub(super) const REMOVE: &str = "removing a point";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Travel {
    Back,
    Forward,
}

/// Whether the change was the step that gives the clip its scale.
fn sets_scale(change: &str) -> bool {
    [SET_LENGTH, SET_MARKS, SET_RECTANGLE].contains(&change)
}

impl Session {
    pub(super) fn edit(&mut self, label: &'static str, change: impl FnOnce(&mut Project)) {
        self.history.edit(label, change);
        self.work();
    }

    pub(super) fn adjust(&mut self, label: &'static str, change: impl FnOnce(&mut Project)) {
        self.history.adjust(label, change);
        self.work();
    }

    /// The drag has ended, so the next one is a new step to undo.
    pub fn settle(&mut self) {
        self.history.settle();
    }

    pub fn can_undo(&self) -> Option<&'static str> {
        if self.draft.is_some() {
            return Some("line");
        }
        if self.is_starting() {
            return Some("tracking");
        }
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> Option<&'static str> {
        self.history.can_redo()
    }

    pub fn undo(&mut self) {
        if self.draft.take().is_some() {
            return;
        }
        if self.is_starting() {
            // Nothing has come of it yet, so there is nothing else to take back.
            self.halt();
            return;
        }
        self.travel(Travel::Back);
    }

    pub fn redo(&mut self) {
        self.draft = None;
        self.travel(Travel::Forward);
    }

    fn travel(&mut self, travel: Travel) {
        self.halt();
        self.resizing = None;
        let before = self.object().marks.clone();
        let parts = self.project().tools.clone();
        let curve = self.object().fit;
        let change = match travel {
            Travel::Back => self.history.undo(),
            Travel::Forward => self.history.redo(),
        };
        let Some(change) = change else {
            return;
        };
        self.found_nothing = false;
        self.work();
        // A tool changes nothing that the steps depend on.
        if parts != self.project().tools {
            return;
        }
        if curve != self.object().fit {
            // Or nothing on show would change.
            self.drawn = None;
        }
        if let (Some(fit), Some(axis)) = (self.object().fit, self.way().axis())
            && fit.axis != axis
        {
            self.chosen = Some((self.kind(), fit.axis.into()));
        }
        // A change to no mark leaves the user with the tool that was in use.
        if [MARK, MOVE, REMOVE].contains(&change) && self.marking {
            self.stay_marking(&before, change, travel);
        } else if sets_scale(change) || before != self.object().marks {
            self.trouble = None;
            self.put_down();
        }
        self.step = self.step_after(change);
        self.prefill_length();
    }

    /// Go on marking by hand, in the frame whose mark came, went or moved.
    fn stay_marking(&mut self, before: &Marks, change: &'static str, travel: Travel) {
        // Marking the last frame puts the tool down, so pick it up again.
        self.tool = Some(Tool::Mark);
        self.trouble = None;
        let now = &self.object().marks;
        let differs = |frame: &&usize| before.get(frame) != now.get(frame);
        let frame = before.keys().chain(now.keys()).find(differs).copied();
        match frame {
            Some(frame) if change == MARK && travel == Travel::Forward => {
                self.move_on_from(frame);
            }
            Some(frame) => self.show(frame),
            None => {}
        }
    }

    /// Where the user should be, now that the project stands as it does.
    fn step_after(&self, change: &'static str) -> Step {
        let (marked, scaled) = (self.is_done(Step::Object), self.is_done(Step::Length));
        match self.step {
            _ if !marked && !scaled && sets_scale(change) => Step::Length,
            _ if !marked && scaled => Step::Object,
            Step::Graph if !marked => Step::Object,
            Step::Object if marked => Step::Graph,
            step => step,
        }
    }
}
