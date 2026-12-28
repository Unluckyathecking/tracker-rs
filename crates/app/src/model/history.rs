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
    /// The revision it began with, which stays while more is added to it.
    step: u64,
    /// The first revision with the same marks, settings and results. Only what the graph
    /// shows of them has changed since.
    content: u64,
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
            step: 0,
            content: 0,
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

    /// The same for two states that differ only in what the graph shows, so that nothing
    /// has to be worked out again for that.
    pub fn content(&self) -> u64 {
        self.now.content
    }

    /// Different for every step to undo, and the same for all that is added to one.
    pub fn step(&self) -> u64 {
        self.now.step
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

    /// The same for a change that no result depends on.
    pub fn adjust_look(&mut self, label: &'static str, change: impl FnOnce(&mut Project)) {
        let content = self.content();
        self.adjust(label, change);
        self.now.content = content;
    }

    /// The drag has ended.
    pub fn settle(&mut self) {
        self.moving = false;
    }

    /// Add to the present step.
    pub fn extend(&mut self, change: impl FnOnce(&mut Project)) {
        change(&mut self.now.project);
        self.now.revision = self.next_revision();
        self.now.content = self.now.revision;
    }

    /// Look at something else, which is no step and leaves what can be done again. No result
    /// may depend on it.
    pub fn look(&mut self, change: impl FnOnce(&mut Project)) {
        let content = self.content();
        self.extend(change);
        self.now.content = content;
    }

    /// Give the clip another name in every state, as that is no change of the user's.
    pub fn rename_clip(&mut self, name: &str) {
        let others = self.past.iter_mut().chain(&mut self.future);
        for entry in others.chain([&mut self.now]) {
            name.clone_into(&mut entry.project.clip.name);
        }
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
        let revision = self.next_revision();
        let entry = Entry {
            label,
            revision,
            step: revision,
            content: revision,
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
    fn a_change_of_looks_can_be_undone_and_leaves_the_content() {
        let mut history = History::new(project());
        history.edit("smooth", |p| p.window = 9);
        let (content, revision) = (history.content(), history.revision());
        for w in 10..13 {
            history.adjust_look("look", |p| p.window = w);
        }
        assert_eq!(history.content(), content);
        assert_ne!(history.revision(), revision);
        history.edit("smooth", |p| p.window = 20);
        assert_ne!(history.content(), content);
        history.undo();
        assert_eq!((history.content(), window(&history)), (content, 12));
        history.undo();
        assert_eq!((history.content(), window(&history)), (content, 9));
    }

    #[test]
    fn what_is_added_belongs_to_the_same_step() {
        let mut history = History::new(project());
        let first = history.step();
        history.edit("tracking", |p| p.window = 9);
        let (step, revision) = (history.step(), history.revision());
        history.extend(|p| p.window = 10);
        assert_eq!(history.step(), step);
        assert_ne!(history.revision(), revision);
        history.edit("tracking", |p| p.window = 11);
        assert_ne!(history.step(), step);
        history.undo();
        assert_eq!(history.step(), step);
        history.undo();
        assert_eq!(history.step(), first);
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
