//! Places that following may have got wrong, until the user has looked at them.
//!
//! Two rules mark them, each in a function of its own so that either can change alone.

use super::{Mark, Project, TrackedObject};

/// How many places before a miss are marked. Not settled: in made-up falls most of the
/// wrong ones were among these, but it has yet to be set on scenes that did not suggest it.
pub const BEFORE_A_MISS: usize = 5;

/// What to say where following lost the object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToCheck {
    /// The frames to look at, in order. Give them to [`Project::confirm`] if all are right.
    pub frames: Vec<usize>,
    pub words: String,
}

/// Found by following, not placed by the user.
fn is_followed(mark: &Mark) -> bool {
    mark.run.is_some() && !mark.is_click()
}

/// `Some may be wrong`, for as many places as there are.
pub(crate) fn may_be_wrong(count: usize) -> String {
    let some = if count == 1 { "It" } else { "Some" };
    format!("{some} may be wrong, and the ± does not allow for that.")
}

impl TrackedObject {
    /// The object is often already lost in the last frames before following notices.
    pub(crate) fn doubt_before_miss(&mut self, missed: usize) {
        let earlier = self.marks.range(..missed).rev();
        let run = earlier
            .filter(|(_, mark)| mark.run.is_some())
            .take_while(|(_, mark)| !mark.is_click());
        let last: Vec<usize> = run.take(BEFORE_A_MISS).map(|(frame, _)| *frame).collect();
        self.to_check.extend(last);
        // Not a place, but `doubt_after_miss` has to know of it even where the user has put
        // one, as such a frame is not in `missed`.
        self.to_check.insert(missed);
    }

    /// What is found again after a miss may be something else, and so may all that follows.
    pub(crate) fn doubt_after_miss(&mut self, found: usize) {
        let mut earlier = self.marks.range(..found).rev();
        let last = earlier.find(|(_, mark)| mark.run.is_some());
        // A run starts with a click, which is never in doubt, so this stays in the run.
        let is_after_miss =
            last.is_some_and(|(last, _)| self.to_check.range(last..&found).next().is_some());
        if is_after_miss {
            self.to_check.insert(found);
        }
    }

    /// Whether a place is still to be checked. Files can name frames without one.
    pub(crate) fn is_to_check(&self, frame: usize) -> bool {
        self.to_check.contains(&frame) && self.marks.get(&frame).is_some_and(is_followed)
    }
}

impl Project {
    /// Frames in use whose places may be wrong and have not been checked, in order. Others
    /// may be wrong too, so never say that they are right.
    pub fn to_check(&self, object: usize) -> Vec<usize> {
        let object = &self.objects[object];
        let frames = object.to_check.iter().copied();
        frames
            .filter(|frame| object.is_to_check(*frame) && self.is_wanted(object, *frame))
            .collect()
    }

    /// What to ask at a frame where following lost the object, if any place just before it
    /// is still to be checked.
    pub fn check_before(&self, object: usize, lost: usize) -> Option<ToCheck> {
        let object = &self.objects[object];
        let earlier = object.marks.range(..lost).rev();
        let followed = earlier
            .filter(|(frame, mark)| is_followed(mark) && self.is_wanted(object, **frame))
            .map(|(frame, _)| *frame);
        let mut frames: Vec<usize> = followed.take_while(|f| object.is_to_check(*f)).collect();
        frames.reverse();
        let places = match frames.len() {
            0 => return None,
            1 => "place".to_owned(),
            n => format!("{n} places"),
        };
        let wrong = may_be_wrong(frames.len());
        Some(ToCheck {
            words: format!("Check the last {places} before this. {wrong}"),
            frames,
        })
    }

    /// The user has looked at these places and they are right.
    pub fn confirm(&mut self, object: usize, frames: &[usize]) {
        let to_check = &mut self.objects[object].to_check;
        for frame in frames {
            to_check.remove(frame);
        }
    }

    /// Whether the user wants a frame.
    pub(crate) fn is_wanted(&self, object: &TrackedObject, frame: usize) -> bool {
        self.range.is_none_or(|range| range.uses(frame)) && !object.left_out.contains(&frame)
    }
}
