//! Where points are missing, and which of the gaps the user wants estimates in.

use super::estimate::{Found, estimate};
use crate::model::Session;
use serde::{Deserialize, Serialize};
use tracker_core::analysis::Row;
use tracker_core::geom::Point;

pub const KEY: &str = "gaps";

/// Gaps of one object to estimate. The numbers come from a file, and each takes a while.
pub const MOST_GAPS: usize = 50;

/// Of all objects together.
const MOST_ASKED: usize = 1000;

/// Pixels that a place may change by when it is written to a file and read again.
const SAME: f64 = 1e-6;

const TOO_MANY: &str = "There are estimates in too many gaps. Remove some of them first.";

const NOT_THERE: &str = "This gap has changed. Look at the list again.";

/// Frames between two neighbouring points where the object should have been found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    /// The frame of the last point before it.
    pub after: usize,
    /// The frame of the first point after it.
    pub before: usize,
    /// The first and the last frame without a point.
    pub first: usize,
    pub last: usize,
    /// How many there are.
    pub missing: usize,
}

/// A gap that the user wants filled. Whoever asked has seen it between these places. If
/// it has grown since, or if the object was followed again, it is another gap.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    /// The number of the object, which it keeps when others are deleted.
    object: u32,
    after: usize,
    before: usize,
    /// Where it was in those two frames, in pixels of the video.
    from: Point,
    to: Point,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filled {
    asked: Vec<Asked>,
}

impl Gap {
    /// Such as `Frame 20` or `Frames 10 to 12`.
    pub fn name(&self) -> String {
        let Self { first, last, .. } = *self;
        match self.missing {
            1 => format!("Frame {first}"),
            n if n == last - first + 1 => format!("Frames {first} to {last}"),
            n => format!("{n} of the frames {first} to {last}"),
        }
    }

    /// Its frames without a point, if the points on both sides were followed.
    pub fn frames(&self, session: &Session) -> impl Iterator<Item = usize> {
        followed(session, self.after, self.before)
    }

    /// As it would be asked for now.
    fn asked(&self, session: &Session) -> Option<Asked> {
        let marks = &session.object().marks;
        Some(Asked {
            object: session.chosen_object().number,
            after: self.after,
            before: self.before,
            from: marks.get(&self.after)?.pixel,
            to: marks.get(&self.before)?.pixel,
        })
    }
}

impl Asked {
    fn is_same(&self, other: &Self) -> bool {
        (self.object, self.after, self.before) == (other.object, other.after, other.before)
            && self.from.distance(other.from) <= SAME
            && self.to.distance(other.to) <= SAME
    }
}

impl Filled {
    pub fn of(session: &Session) -> Result<Self, String> {
        let filled: Self = session.part(KEY)?;
        let is_right = |asked: &Asked| {
            asked.after < asked.before && asked.from.is_finite() && asked.to.is_finite()
        };
        if filled.asked.len() <= MOST_ASKED && filled.asked.iter().all(is_right) {
            Ok(filled)
        } else {
            Err("The estimates in this project make no sense, so they are not shown.".into())
        }
    }

    fn has(&self, session: &Session, gap: &Gap) -> bool {
        let now = gap.asked(session);
        now.is_some_and(|now| self.asked.iter().any(|asked| asked.is_same(&now)))
    }

    /// Forget those of objects that are gone, and of gaps that are.
    fn tidy(&mut self, session: &Session) {
        let chosen = session.chosen_object().number;
        let now = gaps(session);
        let now: Vec<Asked> = now.iter().filter_map(|gap| gap.asked(session)).collect();
        let is_there = |asked: &Asked| {
            if asked.object == chosen {
                now.iter().any(|gap| gap.is_same(asked))
            } else {
                session.objects().iter().any(|o| o.number == asked.object)
            }
        };
        self.asked.retain(is_there);
    }
}

/// Every gap between points of the chosen object, in order of time.
pub fn gaps(session: &Session) -> Vec<Gap> {
    let rows = session.analysis().rows.windows(2);
    rows.filter_map(|pair| between(session, &pair[0], &pair[1]))
        .collect()
}

/// Tracking looks in every frame, but nobody marks every frame by hand. The note on frames
/// without a position counts them in the same way.
fn between(session: &Session, a: &Row, b: &Row) -> Option<Gap> {
    let object = session.object();
    let range = session.project().range;
    let is_used = |frame: &usize| range.is_none_or(|range| range.uses(*frame));
    let ((first, last), missing) = if a.by_hand && b.by_hand {
        return None;
    } else if a.by_hand || b.by_hand {
        let missed = || {
            let missed = object.missed.range(a.frame + 1..b.frame).copied();
            missed.filter(|frame| is_used(frame) && !object.left_out.contains(frame))
        };
        (ends(missed())?, missed().count())
    } else {
        let left_out = object.left_out.range(a.frame + 1..b.frame);
        let left_out = left_out.filter(|frame| is_used(frame)).count();
        // Counted without stepping through them, as the numbers come from a file.
        let missing = ((b.frame - a.frame) / step(session)).saturating_sub(1 + left_out);
        (ends(followed(session, a.frame, b.frame))?, missing)
    };
    (missing > 0).then_some(Gap {
        after: a.frame,
        before: b.frame,
        first,
        last,
        missing,
    })
}

/// The frames without a point between two that were placed by hand, where these are much
/// further apart than others on both sides of them. The graph has a hole there, though
/// nothing looked for the object in it. The first and the last frame.
pub fn passed_over(session: &Session) -> Vec<(usize, usize)> {
    let rows = session.analysis().rows.windows(2);
    let by_hand = rows.filter(|pair| pair.iter().all(|row| row.by_hand));
    let pairs: Vec<(usize, usize)> = by_hand.map(|p| (p[0].frame, p[1].frame)).collect();
    let apart: Vec<usize> = pairs.iter().map(|(a, b)| b - a).collect();
    let holes = pairs.iter().enumerate().filter(|(i, _)| {
        let rhythm = rhythm_around(&apart, *i);
        rhythm.is_some_and(|rhythm| 2 * apart[*i] > 3 * rhythm)
    });
    holes
        .filter_map(|(_, (a, b))| ends(followed(session, *a, *b)))
        .collect()
}

/// How far apart the points are beside this pair. Of both sides the wider, as the user may
/// have begun to mark fewer frames there.
fn rhythm_around(apart: &[usize], at: usize) -> Option<usize> {
    /// So many pairs on a side are enough to know its rhythm in spite of another hole.
    const NEAR: usize = 3;
    let usual = |side: &[usize]| {
        let mut side = side.to_vec();
        side.sort_unstable();
        side.get(side.len().saturating_sub(1) / 2).copied()
    };
    let before = &apart[at.saturating_sub(NEAR)..at];
    let after = &apart[at + 1..apart.len().min(at + 1 + NEAR)];
    match (usual(before), usual(after)) {
        (Some(before), Some(after)) => Some(before.max(after)),
        // At an end the next pair alone can tell a new rhythm from a hole.
        (Some(_), None) => before.last().copied(),
        (None, _) => after.first().copied(),
    }
}

/// The first and the last of them.
fn ends(mut frames: impl DoubleEndedIterator<Item = usize>) -> Option<(usize, usize)> {
    let first = frames.next()?;
    Some((first, frames.next_back().unwrap_or(first)))
}

fn step(session: &Session) -> usize {
    let range = session.project().range;
    range.map_or(1, |range| range.step.get())
}

/// The frames between two followed points where the object should have been found.
fn followed(
    session: &Session,
    after: usize,
    before: usize,
) -> impl DoubleEndedIterator<Item = usize> {
    let left_out = &session.object().left_out;
    let frames = (after..before).step_by(step(session)).skip(1);
    frames.filter(|frame| !left_out.contains(frame))
}

/// The gaps that the user has asked to fill and that are still there, with what came of
/// each.
pub fn found(session: &Session) -> Vec<(Gap, Result<Found, String>)> {
    let filled = Filled::of(session).unwrap_or_default();
    if filled.asked.is_empty() {
        return Vec::new();
    }
    let gaps = gaps(session).into_iter();
    let wanted = gaps.filter(|gap| filled.has(session, gap)).enumerate();
    let found = wanted.map(|(n, gap)| {
        let found = if n < MOST_GAPS {
            estimate(session, &gap)
        } else {
            Err(TOO_MANY.into())
        };
        (gap, found)
    });
    found.collect()
}

/// Fill a gap with estimates, or say why that is not safe and change nothing.
pub fn fill(session: &mut Session, gap: &Gap) -> Result<(), String> {
    let mut filled = Filled::of(session)?;
    let asked = gap.asked(session).filter(|_| gaps(session).contains(gap));
    let asked = asked.ok_or(NOT_THERE)?;
    filled.tidy(session);
    let of_this = filled.asked.iter().filter(|a| a.object == asked.object);
    if of_this.count() >= MOST_GAPS || filled.asked.len() >= MOST_ASKED {
        return Err(TOO_MANY.into());
    }
    estimate(session, gap)?;
    if !filled.has(session, gap) {
        filled.asked.push(asked);
    }
    session.set_part(KEY, "estimated points", &filled)
}

/// Leave a gap empty again.
pub fn empty(session: &mut Session, gap: &Gap) -> Result<(), String> {
    let mut filled = Filled::of(session)?;
    let asked = gap.asked(session).ok_or(NOT_THERE)?;
    filled.tidy(session);
    filled.asked.retain(|other| !other.is_same(&asked));
    session.set_part(KEY, "removing estimates", &filled)
}
