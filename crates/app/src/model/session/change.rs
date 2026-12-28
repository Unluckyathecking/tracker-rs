//! Changing the project, and undoing it.

use super::camera::SET_RECTANGLE;
use super::moving::noting_frames;
use super::{Session, Step, Tool, limits, stack};
use std::collections::BTreeMap;
use tracker_core::project::{Mark, Project};

type Marks = BTreeMap<usize, Mark>;

// Labels of changes that undo needs to tell apart.
pub(super) const SET_LENGTH: &str = "known length";
pub(super) const MARK: &str = "point put by hand";
pub(super) const MOVE: &str = "moving a point";
pub(super) const REMOVE: &str = "removing a point";
pub(super) const TAKE_BACK: &str = "taking back a click";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Travel {
    Back,
    Forward,
}

/// Whether the change was the step that gives the clip its scale.
fn sets_scale(change: &str) -> bool {
    [SET_LENGTH, SET_RECTANGLE].contains(&change)
}

impl Session {
    pub(super) fn edit(&mut self, label: &'static str, change: impl FnOnce(&mut Project)) {
        let frames = self.set_in();
        let change = |project: &mut Project| noting_frames(project, frames, change);
        self.history.edit(label, limits::keeping_up(change));
        self.work();
    }

    pub(super) fn adjust(&mut self, label: &'static str, change: impl FnOnce(&mut Project)) {
        let frames = self.set_in();
        let change = |project: &mut Project| noting_frames(project, frames, change);
        self.history.adjust(label, limits::keeping_up(change));
        self.work();
    }

    /// The frames that a line and the axes are in when they are set now.
    fn set_in(&self) -> (usize, usize) {
        let line = if self.is_drafting() {
            self.draft_in
        } else {
            self.frame
        };
        (line, self.frame)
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
        if self.can_unask() {
            return Some("click");
        }
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> Option<&'static str> {
        self.history.can_redo()
    }

    pub fn undo(&mut self) {
        if self.is_drafting() {
            self.drop_line();
            return;
        }
        if self.is_starting() {
            // Nothing has come of it yet, so there is nothing else to take back.
            self.drop_run();
            return;
        }
        if self.unask() {
            return;
        }
        self.travel(Travel::Back);
    }

    pub fn redo(&mut self) {
        if self.can_redo().is_none() {
            // Nor may it stop what is going on.
            return;
        }
        self.drop_line();
        self.travel(Travel::Forward);
    }

    fn travel(&mut self, travel: Travel) {
        self.drop_run();
        self.stop_asking();
        self.resizing = None;
        let before = self.project().clone();
        let change = match travel {
            Travel::Back => self.history.undo(),
            Travel::Forward => self.history.redo(),
        };
        let Some(change) = change else {
            return;
        };
        self.found_nothing = false;
        self.refused = None;
        self.stay_with_chosen(&before);
        if stack::is_only_graphs(&before, self.project()) {
            // All objects share them, so it is about none, and no tool is in the way.
            self.work();
            self.turn_to_the_one_left(&before, travel == Travel::Forward);
            return;
        }
        let marks = &before.objects[self.object].marks;
        let turned = self.turn_to_changed(&before);
        self.work();
        // A tool changes nothing that the steps depend on, and no look or note does. A length
        // is set together with what was said about its distance.
        let (is_only_limits, is_other_tool) = limits::differences(&before, self.project());
        if is_only_limits {
            self.turn_to_limits(&before);
            return;
        }
        let now = self.project();
        let is_told = is_other_tool || before.notes != now.notes;
        let is_look = is_told && before.objects == now.objects;
        if !turned && is_look && change != SET_LENGTH {
            return;
        }
        if let (Some(fit), Some(axis)) = (self.object().fit, self.way().axis())
            && fit.axis != axis
            && !self.has_stack()
        {
            self.chosen = Some((self.kind(), fit.axis.into()));
        }
        // A change to no mark leaves the user with the tool that was in use.
        if [MARK, MOVE, REMOVE].contains(&change) && self.marking && !turned {
            self.stay_marking(marks, change, travel);
        } else if turned || sets_scale(change) || *marks != self.object().marks {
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
