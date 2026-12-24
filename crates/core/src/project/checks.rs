//! How far the user has got with the places to check, and which ones to look at next.

use super::{Project, Reason, TrackedObject, not_checked};

/// How many places in a row have to be right before the warning about the others becomes a
/// quiet line.
pub const ENOUGH: usize = 5;

/// How many doubtful places there are, among those that a result uses, and what was found
/// when the user looked at them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Checks {
    /// Those nobody has looked at.
    pub left: usize,
    /// Those the user has looked at and found right.
    pub checked: usize,
    /// How many were right since the last one that was wrong, used here or not.
    pub right_in_a_row: usize,
    pub reason: Reason,
}

impl Checks {
    /// Whether enough were right to say so quietly. Only places that the result uses count.
    pub fn are_enough(self) -> bool {
        self.checked.min(self.right_in_a_row) >= ENOUGH
    }

    /// Whether what there is to say is only advice, and no warning.
    pub fn is_advice(self) -> bool {
        self.are_enough() || self.reason.is_advice()
    }

    /// What to put before it, so that it is told apart without colour.
    pub fn label(self) -> &'static str {
        if self.is_advice() { "Note" } else { "Warning" }
    }

    /// `5 of 60 places checked. The others may still be wrong.`, once enough were right and
    /// while there are others.
    pub fn told(self) -> Option<String> {
        let others = match self.left {
            0 => return None,
            1 => "The other one",
            _ => "The others",
        };
        let all = self.left + self.checked;
        let told = format!(
            "{} of {all} places checked. {others} may still be wrong.",
            self.checked
        );
        self.are_enough().then_some(told)
    }

    /// See [`Reason::of_run`].
    pub fn run_words(self) -> Option<String> {
        self.reason.of_run(self.left)
    }

    /// See [`not_checked`].
    pub(crate) fn not_checked(self, places: &str) -> String {
        not_checked(places, self.left, self.reason)
    }
}

impl Project {
    /// Every doubtful place of an object that is in use.
    pub fn checks(&self, object: usize) -> Checks {
        Checks {
            left: self.to_check(object).len(),
            checked: self.checked(object).len(),
            ..self.objects[object].checks()
        }
    }
}

impl TrackedObject {
    /// What is known without counting places.
    pub(crate) fn checks(&self) -> Checks {
        Checks {
            right_in_a_row: self.right_in_a_row,
            reason: self.reason(),
            ..Checks::default()
        }
    }

    /// Which of these places to look at next, in order: those that show best whether following
    /// went wrong, until enough in a row were right, and then all of them.
    pub fn look_at(&self, checks: Checks, left: Vec<usize>) -> Vec<usize> {
        if checks.are_enough() {
            return left;
        }
        let wanted = ENOUGH - checks.checked.min(checks.right_in_a_row);
        self.most_telling(left, wanted)
    }

    /// So many of these places, in order: where the object moved fastest, as that is where
    /// following most often loses it. Nothing else decides which are looked at.
    fn most_telling(&self, places: Vec<usize>, wanted: usize) -> Vec<usize> {
        let mut fastest: Vec<(f64, usize)> =
            places.into_iter().map(|k| (self.moved(k), k)).collect();
        fastest.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut told: Vec<usize> = fastest.into_iter().take(wanted).map(|(_, k)| k).collect();
        told.sort_unstable();
        told
    }

    /// How far the object moved in each frame since the place before, in pixels.
    fn moved(&self, frame: usize) -> f64 {
        let before = self.marks.range(..frame).next_back();
        match (before, self.marks.get(&frame)) {
            (Some((k, a)), Some(b)) => a.pixel.distance(b.pixel) / (frame - k) as f64,
            _ => 0.0,
        }
    }
}
