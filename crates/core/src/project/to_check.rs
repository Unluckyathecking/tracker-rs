//! Places that following may have got wrong, until the user has looked at them.
//!
//! Three rules mark them, each in a function of its own so that any can change alone.

use super::{ENOUGH, Mark, Project, TrackedObject};

/// How many places before a miss are marked. Not settled: in made-up falls most of the
/// wrong ones were among these, but it has yet to be set on scenes that did not suggest it.
pub const BEFORE_A_MISS: usize = 5;

/// Radii between one picture and the next that make all of a run to check. In made-up falls
/// followed from a click alone, every run with wrong places and no miss was above this, the
/// slowest at 1.77. So were most runs with nothing wrong.
///
/// The size cannot narrow it down. In just those runs the radius was often the usual one, as
/// no outline was found, or that of a smear.
const FAR: f64 = 1.5;

/// What to say where an object moved far for its size and was never lost. Most of its places
/// are right, so this does not sound like a fault.
const FAST: &str = "This object moved fast, so some places may be wrong.";
const LOST_AND_FAST: &str = "The object was lost, and it moved fast, so some places may be wrong.";

/// Why places are to check. It decides how to say so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reason {
    #[default]
    Lost,
    Fast,
    LostAndFast,
}

impl Reason {
    /// What to say of a whole run with so many places left to check, and what to do. Without
    /// it, only places near a loss are to check.
    pub fn of_run(self, left: usize) -> Option<String> {
        let words = match self {
            Self::Lost => return None,
            Self::Fast => FAST,
            Self::LostAndFast => LOST_AND_FAST,
        };
        Some(if left > ENOUGH {
            format!("{words} Check the {ENOUGH} fastest.")
        } else {
            format!("{words} Check each of them.")
        })
    }

    /// Whether this is only advice, and not a sign that something went wrong.
    pub fn is_advice(self) -> bool {
        self == Self::Fast
    }

    /// What to put before it, so that it is told apart without colour.
    pub fn label(self) -> &'static str {
        if self.is_advice() { "Note" } else { "Warning" }
    }
}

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
fn may_be_wrong(count: usize) -> String {
    let some = if count == 1 { "It" } else { "Some" };
    format!("{some} may be wrong, and the uncertainty does not allow for that.")
}

/// Says that places have not been checked, and why that matters. `places` is how a sentence
/// about so many of them starts, up to `has` or `have`.
pub(crate) fn not_checked(places: &str, count: usize, reason: Reason) -> String {
    if let Some(words) = reason.of_run(count) {
        return format!(
            "{words} {places} not been checked, and the uncertainty does not allow for that."
        );
    }
    let wrong = may_be_wrong(count);
    format!("{places} not been checked. {wrong}")
}

impl TrackedObject {
    /// The object is often already lost in the last frames before following notices.
    pub(crate) fn doubt_before_miss(&mut self, missed: usize) {
        let earlier = self.marks.range(..missed).rev();
        let run = earlier
            .filter(|(_, mark)| mark.run.is_some())
            .take_while(|(_, mark)| !mark.is_click());
        let last: Vec<usize> = run.take(BEFORE_A_MISS).map(|(frame, _)| *frame).collect();
        last.into_iter().for_each(|frame| self.doubt(frame));
    }

    /// What is found again after a miss may be something else, and so may all that follows.
    pub(crate) fn doubt_after_miss(&mut self, found: usize) {
        // A click takes all doubt from the frames ahead of it, so any since then is of this run.
        let is_after_miss = self
            .to_check
            .range(..found)
            .next_back()
            .is_some_and(|last| {
                let mut since = self.marks.range(last..&found);
                !since.any(|(_, mark)| mark.is_click())
            });
        if is_after_miss {
            self.doubt(found);
        }
    }

    /// An object that moves far for its size can be lost with no miss to show it, and slowly,
    /// so this doubts all of its run, from the click on. [`Self::doubt_after_miss`] then
    /// does the same for the places still to come.
    pub(crate) fn doubt_if_fast(&mut self, found: usize) {
        let Some(mark) = self.marks.get(&found) else {
            return;
        };
        let of_run = |(_, other): &(&usize, &Mark)| other.run == mark.run;
        let Some((earlier, before)) = self.marks.range(..found).rev().find(of_run) else {
            return;
        };
        let moved = before.pixel.distance(mark.pixel) / (found - earlier) as f64;
        if moved <= FAR * mark.radius {
            return;
        }
        let run = self.marks.range(..=found).filter(of_run);
        let followed = run.filter(|(_, mark)| is_followed(mark));
        let frames: Vec<usize> = followed.map(|(frame, _)| *frame).collect();
        frames.into_iter().for_each(|frame| self.doubt(frame));
        self.hard_to_follow = true;
    }

    pub fn reason(&self) -> Reason {
        match (self.hard_to_follow, self.missed.is_empty()) {
            (false, _) => Reason::Lost,
            (true, true) => Reason::Fast,
            (true, false) => Reason::LostAndFast,
        }
    }

    /// Have a place checked, whatever was known of it. What was right before says nothing
    /// about it.
    pub(crate) fn doubt(&mut self, frame: usize) {
        self.checked.remove(&frame);
        self.to_check.insert(frame);
        self.right_in_a_row = 0;
    }

    /// The place in a frame is about to change or go. If it was doubtful, following was
    /// wrong there, and may be in the others too.
    pub(super) fn settle(&mut self, frame: usize) {
        if self.is_to_check(frame) || self.is_checked(frame) {
            self.right_in_a_row = 0;
        }
        self.checked.remove(&frame);
    }

    /// Whether a place is still to be checked. Files can name frames without one.
    pub(crate) fn is_to_check(&self, frame: usize) -> bool {
        self.to_check.contains(&frame) && self.marks.get(&frame).is_some_and(is_followed)
    }

    /// Whether a place was doubtful until the user looked at it.
    pub(crate) fn is_checked(&self, frame: usize) -> bool {
        self.checked.contains(&frame)
            && !self.to_check.contains(&frame)
            && self.marks.get(&frame).is_some_and(is_followed)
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

    /// Frames in use whose places were to check and were found right, in order.
    pub fn checked(&self, object: usize) -> Vec<usize> {
        let object = &self.objects[object];
        let frames = object.checked.iter().copied();
        frames
            .filter(|frame| object.is_checked(*frame) && self.is_wanted(object, *frame))
            .collect()
    }

    /// What to ask at a frame where following lost the object, if any place just before it
    /// is still to be checked. It looks no further back than the click, and asks for no more
    /// than [`BEFORE_A_MISS`] places at once.
    pub fn check_before(&self, object: usize, lost: usize) -> Option<ToCheck> {
        let object = &self.objects[object];
        let earlier = object.marks.range(..lost).rev();
        let followed = earlier
            .take_while(|(_, mark)| !mark.is_click())
            .filter(|(frame, mark)| is_followed(mark) && self.is_wanted(object, **frame))
            .map(|(frame, _)| *frame);
        let to_check = followed.take_while(|f| object.is_to_check(*f));
        let mut frames: Vec<usize> = to_check.take(BEFORE_A_MISS).collect();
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
        let object = &mut self.objects[object];
        for frame in frames {
            if object.is_to_check(*frame) {
                object.to_check.remove(frame);
                object.checked.insert(*frame);
                object.right_in_a_row = object.right_in_a_row.saturating_add(1);
            }
        }
    }

    /// Whether the user wants a frame.
    pub(crate) fn is_wanted(&self, object: &TrackedObject, frame: usize) -> bool {
        self.range.is_none_or(|range| range.uses(frame)) && !object.left_out.contains(&frame)
    }
}
