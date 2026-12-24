//! Undo and redo, by keeping whole copies. A project is a few kilobytes.

use tracker_core::project::Project;

/// Steps kept. Old ones are forgotten.
const KEPT: usize = 200;

#[derive(Clone, Debug)]
struct Entry {
    /// The change that led here.
    label: &'static str,
    /// Different for every state there has been.
    revision: u64,
    project: Project,
}

#[derive(Clone, Debug)]
pub struct History {
    past: Vec<Entry>,
    now: Entry,
    /// The next to redo is last.
    future: Vec<Entry>,
    revisions: u64,
    /// Whether a drag or the like is still adding to the present step.
    moving: bool,
}

impl History {
    pub fn new(project: Project) -> Self {
        let now = Entry {
            label: "",
            revision: 0,
            project,
        };
        Self {
            past: Vec::new(),
            now,
            future: Vec::new(),
            revisions: 0,
            moving: false,
        }
    }

    pub fn now(&self) -> &Project {
        &self.now.project
    }

    pub fn revision(&self) -> u64 {
        self.now.revision
    }

    /// Make a change that can be undone. Nothing is recorded if nothing changed.
    pub fn edit(&mut self, label: &'static str, change: impl FnOnce(&mut Project)) {
        self.settle();
        self.record(label, change);
    }

    /// Make a change that joins the ones before it since the last [`Self::settle`],
    /// so that a whole drag is undone at once.
    pub fn adjust(&mut self, label: &'static str, change: impl FnOnce(&mut Project)) {
        if self.moving && self.now.label == label {
            self.extend(change);
        } else {
            self.moving = self.record(label, change);
        }
    }

    /// The drag has ended.
    pub fn settle(&mut self) {
        self.moving = false;
    }

    /// Take back what [`Self::adjust`] has done since the last [`Self::settle`], as if
    /// it had never been.
    pub fn give_up(&mut self) {
        if std::mem::take(&mut self.moving)
            && let Some(before) = self.past.pop()
        {
            self.now = before;
        }
    }

    /// Add to the present step.
    pub fn extend(&mut self, change: impl FnOnce(&mut Project)) {
        change(&mut self.now.project);
        self.now.revision = self.next_revision();
    }

    pub fn undo(&mut self) -> Option<&'static str> {
        self.settle();
        let before = self.past.pop()?;
        let undone = std::mem::replace(&mut self.now, before);
        let label = undone.label;
        self.future.push(undone);
        Some(label)
    }

    pub fn redo(&mut self) -> Option<&'static str> {
        self.settle();
        let after = self.future.pop()?;
        self.past.push(std::mem::replace(&mut self.now, after));
        Some(self.now.label)
    }

    pub fn can_undo(&self) -> Option<&'static str> {
        (!self.past.is_empty()).then_some(self.now.label)
    }

    pub fn can_redo(&self) -> Option<&'static str> {
        self.future.last().map(|e| e.label)
    }

    fn record(&mut self, label: &'static str, change: impl FnOnce(&mut Project)) -> bool {
        let mut project = self.now.project.clone();
        change(&mut project);
        if project == self.now.project {
            return false;
        }
        let entry = Entry {
            label,
            revision: self.next_revision(),
            project,
        };
        self.past.push(std::mem::replace(&mut self.now, entry));
        if self.past.len() > KEPT {
            self.past.remove(0);
        }
        self.future.clear();
        true
    }

    fn next_revision(&mut self) -> u64 {
        self.revisions += 1;
        self.revisions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::project;

    fn window(history: &History) -> usize {
        history.now().window
    }

    #[test]
    fn a_change_can_be_undone_and_redone() {
        let mut history = History::new(project());
        let first = window(&history);
        history.edit("smooth", |p| p.window = 9);
        assert_eq!(history.can_undo(), Some("smooth"));
        assert_eq!(history.undo(), Some("smooth"));
        assert_eq!((window(&history), history.can_undo()), (first, None));
        assert_eq!(history.redo(), Some("smooth"));
        assert_eq!(window(&history), 9);
    }

    #[test]
    fn a_drag_is_one_step_and_the_next_drag_another() {
        let mut history = History::new(project());
        let first = window(&history);
        for w in 10..15 {
            history.adjust("smooth", |p| p.window = w);
        }
        history.settle();
        history.adjust("smooth", |p| p.window = 20);
        history.undo();
        assert_eq!(window(&history), 14);
        history.undo();
        assert_eq!(window(&history), first);
    }

    #[test]
    fn a_drag_that_is_given_up_leaves_no_step() {
        let mut history = History::new(project());
        history.adjust("smooth", |p| p.window = 9);
        history.settle();
        let (before, revision) = (history.now().clone(), history.revision());
        // Nothing has moved yet.
        history.give_up();
        assert_eq!(history.now(), &before);
        for w in 10..15 {
            history.adjust("smooth", |p| p.window = w);
        }
        history.give_up();
        assert_eq!(history.now(), &before);
        assert_eq!(history.revision(), revision);
        assert_eq!(history.can_redo(), None);
        history.undo();
        assert_eq!(history.can_undo(), None);
    }

    #[test]
    fn a_new_change_forgets_what_was_undone() {
        let mut history = History::new(project());
        history.edit("smooth", |p| p.window = 9);
        history.undo();
        history.edit("speed", |p| p.filmed_at = Some(240.0));
        assert_eq!(history.can_redo(), None);
    }

    #[test]
    fn changing_nothing_is_not_a_step() {
        let mut history = History::new(project());
        history.edit("smooth", |p| p.window += 0);
        assert_eq!(history.can_undo(), None);
    }

    #[test]
    fn undoing_returns_to_the_same_revision() {
        let mut history = History::new(project());
        history.edit("smooth", |p| p.window = 9);
        let saved = history.revision();
        history.edit("smooth", |p| p.window = 11);
        assert_ne!(history.revision(), saved);
        history.undo();
        assert_eq!(history.revision(), saved);
    }
}
