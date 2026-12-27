//! Pictures with the effects of tools on them, kept ready to show beside the video's own.

use super::{Clip, Effect, Job, Picture, Pictures};
use std::collections::BTreeSet;

/// Memory to spend on them, in bytes. The video's own are kept as well.
const BUDGET: usize = 128 << 20;

/// How long other settings wait for the picture on its way, in seconds. Longer than most
/// pictures take, and no longer than anybody waits for what they no longer want.
const PATIENCE: f64 = 1.0;

/// What a picture on the screen is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Edition {
    /// The video's own, as that was asked for.
    #[default]
    Original,
    /// The video's own, as the changed one could not be made.
    Refused,
    /// With effects on it. The number is another for other effects.
    Changed(u64),
    /// The same, but some earlier frames that belong in it cannot be read.
    WithGaps(u64),
}

#[derive(Clone, Debug)]
pub(super) struct Changed {
    /// Those that the pictures were made with.
    effects: Vec<Effect>,
    /// Counts how often they were others.
    edition: u64,
    /// The last request with other effects.
    before: u64,
    /// When the last request was made, in seconds.
    since: f64,
    /// Frames whose pictures were made without some that belong in them.
    with_gaps: BTreeSet<usize>,
    pictures: Pictures,
}

impl Default for Changed {
    fn default() -> Self {
        Self {
            effects: Vec::new(),
            edition: 0,
            before: 0,
            since: 0.0,
            with_gaps: BTreeSet::new(),
            pictures: Pictures::holding(BUDGET),
        }
    }
}

impl Changed {
    pub fn add(&mut self, request: u64, picture: Picture, has_gaps: bool, shown: usize) {
        if request > self.before {
            if has_gaps {
                self.with_gaps.insert(picture.frame);
            }
            self.pictures.add(picture, shown);
        }
    }

    pub fn done(&mut self, request: u64) {
        self.pictures.done(request);
    }

    /// The changed picture of a frame, if it is ready.
    pub fn get(&self, frame: usize) -> Option<(&Picture, Edition)> {
        let picture = self.pictures.get(frame)?;
        let edition = if self.with_gaps.contains(&frame) {
            Edition::WithGaps(self.edition)
        } else {
            Edition::Changed(self.edition)
        };
        Some((picture, edition))
    }

    /// Whether there is no use in waiting for it.
    pub fn has_none(&self, frame: usize) -> bool {
        self.pictures.has_none(frame)
    }

    /// What to ask for next, if anything, to have `frame` ready with these effects.
    /// `are_seen` says whether they are on show now, and `now` is a time in seconds.
    pub fn next(
        &mut self,
        wanted: &[Effect],
        are_seen: bool,
        frame: usize,
        clip: &Clip,
        now: f64,
    ) -> Option<Job> {
        // More of them would only take time from what is wanted now, such as tracking.
        let is_stopped = !are_seen && self.pictures.give_up_waiting();
        if self.effects != wanted {
            // While a slider is dragged the effects are others at every look. Unless each gets
            // its picture, nothing would be seen before the hand rests.
            let is_worth_it = now - self.since < PATIENCE;
            if !wanted.is_empty() && is_worth_it && self.pictures.awaits(frame) {
                return None;
            }
            self.effects = wanted.to_vec();
            self.edition += 1;
            self.before = self.pictures.start_again();
            self.with_gaps.clear();
            if wanted.is_empty() {
                return Some(Job::StopPainting);
            }
        }
        if !are_seen {
            return is_stopped.then_some(Job::PausePainting);
        }
        if wanted.is_empty() {
            return None;
        }
        let Job::Show { request, from, to } = self.pictures.ask(frame, clip)? else {
            return None;
        };
        self.since = now;
        // Going back, those after the frame are mostly here.
        let is_new = |f: &usize| self.pictures.get(*f).is_none();
        let to = (from..=to).rev().find(is_new).unwrap_or(from);
        Some(Job::Paint {
            request,
            effects: self.effects.clone(),
            first: frame.clamp(from, to),
            from,
            to,
        })
    }
}
