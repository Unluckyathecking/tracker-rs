//! Bounces that the user has confirmed. Speeds are worked out on each side alone, as
//! smoothing across one gives a speed that the object never had.

use super::{Analysis, Row};
use crate::kinematics::{Sample, misfit};
use crate::project::TrackedObject;
use std::ops::Range;

/// Points before and after a likely bounce that help to place it.
const BESIDE: usize = 6;

/// Fewest on each side. Any three lie on some parabola, so a fourth has to agree.
const LEAST: usize = 4;

/// How far off, in points, the frame may be that somebody took for the bounce.
const OFF: usize = 2;

const ACROSS: &str = "This curve goes across a bounce, so its numbers fit neither side. \
     Drag the ends of the fitted part on the graph to fit one side only.";

/// How many bounces came before each of these frames, which are in order.
pub(super) fn sides(object: &TrackedObject, frames: impl Iterator<Item = usize>) -> Vec<usize> {
    let mut bounces = object.bounces.iter().peekable();
    let mut side = 0;
    let side_of = |frame: usize| {
        while bounces.next_if(|bounce| **bounce <= frame).is_some() {
            side += 1;
        }
        side
    };
    frames.map(side_of).collect()
}

/// The bounces that part two points. Others change nothing.
pub(super) fn between(object: &TrackedObject, rows: &[Row]) -> Vec<usize> {
    let (Some(first), Some(last)) = (rows.first(), rows.last()) else {
        return Vec::new();
    };
    let parts = |bounce: &usize| (first.frame + 1..=last.frame).contains(bounce);
    object.bounces.iter().copied().filter(parts).collect()
}

pub(super) fn note(bounces: &[usize]) -> Option<String> {
    let which = match bounces {
        [] => return None,
        [one] => format!("a bounce just before frame {one}"),
        many => format!("{} bounces", many.len()),
    };
    Some(format!(
        "You marked {which}. Speeds and accelerations are worked out from the points on one side \
         alone, which takes at least three."
    ))
}

impl Analysis {
    /// Whether the object bounced after the point in one frame and before the point in
    /// a later one.
    pub fn is_split(&self, after: usize, before: usize) -> bool {
        let next = self.bounces.partition_point(|bounce| *bounce <= after);
        self.bounces
            .get(next)
            .is_some_and(|bounce| *bounce <= before)
    }

    /// What to say about a curve through these points if a bounce parts them.
    pub(super) fn across(&self, runs: &[Vec<&Row>]) -> Option<String> {
        let frames = || runs.iter().flatten().map(|row| row.frame);
        let is_across = self.is_split(frames().min()?, frames().max()?);
        is_across.then(|| ACROSS.into())
    }

    /// The first point after a bounce that somebody saw near this frame: where the
    /// points on both sides fit best to a smooth motion each. With too few points to
    /// tell, it is the point in this frame or the next. None if there is nothing to
    /// part.
    pub fn bounce_near(&self, frame: usize) -> Option<usize> {
        let at = self.rows.partition_point(|row| row.frame < frame);
        let plain = self.rows.get(at.max(1))?.frame;
        let run = self.rows.get(at)?.run;
        let is_beside = |row: &&Row| {
            let (low, high) = (row.frame.min(frame), row.frame.max(frame));
            row.run == run && !self.is_split(low, high)
        };
        let rows: Vec<&Row> = self.rows.iter().filter(is_beside).collect();
        let at = rows.partition_point(|row| row.frame < frame);
        let samples: Vec<Sample> = rows.iter().map(|row| row.sample()).collect();
        let cuts = at.saturating_sub(OFF - 1)..(at + OFF + 1).min(rows.len());
        let best = best_cut(&samples, cuts);
        Some(best.map_or(plain, |cut| rows[cut].frame))
    }
}

/// Which of these places to cut leaves two pieces that are smoothest. Every cut is
/// judged by the same points.
fn best_cut(samples: &[Sample], cuts: Range<usize>) -> Option<usize> {
    let from = cuts.start.saturating_sub(BESIDE);
    let to = (cuts.end + BESIDE).min(samples.len());
    let left = |cut: usize| {
        let (before, after) = (samples.get(from..cut)?, samples.get(cut..to)?);
        let enough = before.len() >= LEAST && after.len() >= LEAST;
        let sum = misfit(before)? + misfit(after)?;
        (enough && sum.is_finite()).then_some((cut, sum))
    };
    let best = cuts.filter_map(left).min_by(|a, b| a.1.total_cmp(&b.1));
    best.map(|(cut, _)| cut)
}
