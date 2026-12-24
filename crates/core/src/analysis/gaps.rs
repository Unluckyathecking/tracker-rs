//! Where points are missing between others.

use super::Row;
use super::runs::is_wanted;
use crate::project::{Project, TrackedObject};

/// Frames between two neighbouring points where the object should have been found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    /// The frame of the last point before it.
    pub after: usize,
    /// The frame of the first point after it.
    pub before: usize,
    /// The first and the last frame without a position.
    pub first: usize,
    pub last: usize,
    /// How many there are.
    pub missing: usize,
}

/// Every gap between points, in order of time.
pub(super) fn find(project: &Project, object: &TrackedObject, rows: &[Row]) -> Vec<Gap> {
    rows.windows(2)
        .filter_map(|pair| between(project, object, &pair[0], &pair[1]))
        .collect()
}

/// Tracking looks in every frame, but nobody marks every frame by hand.
fn between(project: &Project, object: &TrackedObject, a: &Row, b: &Row) -> Option<Gap> {
    let ((first, last), missing) = if a.by_hand && b.by_hand {
        return None;
    } else if a.by_hand || b.by_hand {
        let missed = || {
            let missed = object.missed.range(a.frame + 1..b.frame).copied();
            missed.filter(|frame| is_wanted(project, object, *frame))
        };
        (ends(missed())?, missed().count())
    } else {
        let step = step(project);
        let used = |f: &&usize| project.range.is_none_or(|range| range.uses(**f));
        let left_out = object.left_out.range(a.frame + 1..b.frame).filter(used);
        // Counted without stepping through them, as the numbers come from a file.
        let missing = ((b.frame - a.frame) / step).saturating_sub(1 + left_out.count());
        (ends(tracked(project, object, a.frame, b.frame))?, missing)
    };
    Some(Gap {
        after: a.frame,
        before: b.frame,
        first,
        last,
        missing,
    })
}

/// The first and the last of them.
fn ends(mut frames: impl DoubleEndedIterator<Item = usize>) -> Option<(usize, usize)> {
    let first = frames.next()?;
    Some((first, frames.next_back().unwrap_or(first)))
}

fn step(project: &Project) -> usize {
    project.range.map_or(1, |range| range.step.get())
}

/// The frames between two followed points where the object should have been found.
fn tracked(
    project: &Project,
    object: &TrackedObject,
    after: usize,
    before: usize,
) -> impl DoubleEndedIterator<Item = usize> {
    let frames = (after..before).step_by(step(project)).skip(1);
    frames.filter(|frame| !object.left_out.contains(frame))
}

impl Gap {
    /// Its missing frames, if the points on both sides were followed.
    pub(super) fn frames(
        &self,
        project: &Project,
        object: &TrackedObject,
    ) -> impl Iterator<Item = usize> {
        tracked(project, object, self.after, self.before)
    }
}
