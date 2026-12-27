//! Places that following may have got wrong, until the user has looked at them.
//!
//! Four rules mark them, each in a function of its own so that any can change alone.

use super::{Mark, Project, TrackedObject};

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

/// What to say where an object moved fast for its size and was never lost. Most of its places
/// are right, so this says what to do and does not sound like a fault.
pub const FAST: &str = "This object moved fast for its size, so some places may be wrong. Check \
                        them, or mark it by hand. This note stays until all are checked.";

/// Why places are to check. It decides how to say so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reason {
    #[default]
    Lost,
    Fast,
    LostAndFast,
    /// Whatever else went wrong, as this is what to look for.
    Slid,
}

impl Reason {
    /// What to say of a whole run. Without it, only places near a loss are to check.
    pub fn of_run(self) -> Option<&'static str> {
        match self {
            Self::Lost => None,
            Self::Fast => Some(FAST),
            Self::LostAndFast => Some(
                "The object was lost, and it moved fast for its size, so some places may be \
                 wrong. Check them, or mark it by hand. This warning stays until all are \
                 checked.",
            ),
            Self::Slid => Some(
                "The outline may have slid along the object, so some places may be wrong. Check \
                 that it stays on the same part, or mark it by hand. This warning stays until \
                 all are checked.",
            ),
        }
    }

    /// The reason for two objects together.
    pub(crate) fn and(self, other: Self) -> Self {
        if self == other {
            self
        } else if self == Self::Slid || other == Self::Slid {
            Self::Slid
        } else {
            Self::LostAndFast
        }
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

/// Why it matters that so many places have not been checked. `told` is a sentence that says
/// so, without its full stop.
pub(crate) fn not_checked(told: &str, count: usize, reason: Reason) -> String {
    if let Some(words) = reason.of_run() {
        return format!("{words} {told}, and the uncertainty does not allow for that.");
    }
    let wrong = may_be_wrong(count);
    format!("{told}. {wrong}")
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
        self.was_lost = true;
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

    /// An object that moves fast for its size can be lost with no miss to show it, and slowly,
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

    /// A circle that slides does so slowly, with no miss to show it, and never comes back.
    /// This doubts the places from the first where it can have begun to where that was
    /// noticed. [`Self::doubt_after_miss`] then does the same for those still to come.
    pub(crate) fn doubt_if_slid(&mut self, from: usize, noticed: usize) {
        (from..=noticed).for_each(|frame| self.doubt(frame));
        self.may_have_slid = true;
    }

    pub fn reason(&self) -> Reason {
        if self.may_have_slid {
            return Reason::Slid;
        }
        match (self.hard_to_follow, self.was_lost) {
            (false, _) => Reason::Lost,
            (true, false) => Reason::Fast,
            (true, true) => Reason::LostAndFast,
        }
    }

    /// Have the place in a frame checked.
    pub(crate) fn doubt(&mut self, frame: usize) {
        self.to_check.insert(frame);
    }

    /// Take away a place, and what was said about it alone.
    pub fn take_away(&mut self, frame: usize) {
        self.marks.remove(&frame);
        self.moved_together.remove(&frame);
    }

    /// Whether the user put the object here, and following has to leave it. One that was only
    /// moved together with others, and is still to be checked, is as doubtful as before.
    pub fn is_corrected(&self, frame: usize) -> bool {
        let by_hand = self.marks.get(&frame).is_some_and(|m| m.run.is_none());
        by_hand && !(self.moved_together.contains(&frame) && self.is_to_check(frame))
    }

    /// Take away what following found in these frames, and keep what the user corrected.
    pub fn drop_followed(&mut self, is_wanted: impl Fn(usize) -> bool) {
        let frames = self.marks.keys().copied();
        let wrong = frames.filter(|frame| is_wanted(*frame) && !self.is_corrected(*frame));
        let wrong: Vec<usize> = wrong.collect();
        wrong.into_iter().for_each(|frame| self.take_away(frame));
    }

    /// Whether a place is still to be checked. Files can name frames without one.
    pub(crate) fn is_to_check(&self, frame: usize) -> bool {
        let may_be_wrong = |mark: &Mark| is_followed(mark) || self.moved_together.contains(&frame);
        self.to_check.contains(&frame) && self.marks.get(&frame).is_some_and(may_be_wrong)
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

    /// Put marks in the place of those in their frames, moved together by one amount. That says
    /// nothing about whether each of them was right.
    pub fn move_together(&mut self, object: usize, marks: impl IntoIterator<Item = (usize, Mark)>) {
        for (frame, mark) in marks {
            let is_to_check = self.objects[object].is_to_check(frame);
            self.put(object, frame, mark);
            if is_to_check {
                self.objects[object].moved_together.insert(frame);
            }
        }
    }

    /// The user has looked at these places and they are right.
    pub fn confirm(&mut self, object: usize, frames: &[usize]) {
        let object = &mut self.objects[object];
        for frame in frames {
            object.to_check.remove(frame);
            object.moved_together.remove(frame);
        }
    }

    /// Whether the user wants a frame.
    pub(crate) fn is_wanted(&self, object: &TrackedObject, frame: usize) -> bool {
        self.range.is_none_or(|range| range.uses(frame)) && !object.left_out.contains(&frame)
    }
}
