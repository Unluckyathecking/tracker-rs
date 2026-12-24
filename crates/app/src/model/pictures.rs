//! Pictures kept ready to show, and which to ask for next.

use super::{Job, Picture};
use std::collections::BTreeMap;

/// Memory to spend on pictures, in bytes.
const BUDGET: usize = 256 << 20;

/// Ask for more when fewer than this many are ready after the one shown.
const NEEDED: usize = 8;

/// Pictures asked for at a time, and how many of them come before the one wanted
/// when moving backwards.
const BATCH: usize = 24;
const BEHIND: usize = 12;

#[derive(Debug, Default)]
pub struct Pictures {
    kept: BTreeMap<usize, Picture>,
    bytes: usize,
    /// The frames last asked for, and the next of them expected.
    asked: Option<Asked>,
}

#[derive(Clone, Copy, Debug)]
struct Asked {
    from: usize,
    to: usize,
    next: usize,
}

impl Pictures {
    pub fn get(&self, frame: usize) -> Option<&Picture> {
        self.kept.get(&frame)
    }

    /// The latest picture kept from `after` up to `frame`, for showing progress
    /// when pictures come slower than points.
    pub fn latest(&self, after: usize, frame: usize) -> Option<&Picture> {
        let range = after.min(frame)..=frame;
        self.kept.range(range).next_back().map(|(_, p)| p)
    }

    /// Keep a picture, and drop those furthest from `shown` if there are too many.
    pub fn add(&mut self, picture: Picture, shown: usize) {
        if let Some(asked) = &mut self.asked
            && (asked.from..=asked.to).contains(&picture.frame)
        {
            asked.next = asked.next.max(picture.frame + 1);
        }
        self.bytes += picture.rgba.len();
        if let Some(old) = self.kept.insert(picture.frame, picture) {
            self.bytes -= old.rgba.len();
        }
        while self.bytes > BUDGET && self.kept.len() > 1 {
            let (first, last) = (self.kept.first_key_value(), self.kept.last_key_value());
            let (Some((first, _)), Some((last, _))) = (first, last) else {
                break;
            };
            let furthest = if shown.abs_diff(*first) > shown.abs_diff(*last) {
                *first
            } else {
                *last
            };
            if let Some(dropped) = self.kept.remove(&furthest) {
                self.bytes -= dropped.rgba.len();
            }
        }
    }

    /// What to ask for so that `frame` and those after it are ready. Nothing if
    /// they are here or on their way.
    pub fn ask(&mut self, frame: usize, last: usize) -> Option<Job> {
        let soon = frame..=(frame + NEEDED).min(last);
        let missing = soon
            .into_iter()
            .find(|f| !self.kept.contains_key(f) && !self.is_settled(*f))?;
        let backwards = self.asked.is_some_and(|a| missing < a.from);
        let from = if backwards {
            missing.saturating_sub(BEHIND)
        } else {
            missing
        };
        let to = (missing + BATCH).min(last);
        self.asked = Some(Asked {
            from,
            to,
            next: from,
        });
        Some(Job::Show { from, to })
    }

    /// Whether a frame is on its way, or was asked for and the file has no picture
    /// for it. Asking again would go on for ever.
    fn is_settled(&self, frame: usize) -> bool {
        self.asked.is_some_and(|a| {
            (a.from..=a.to).contains(&frame) && (frame >= a.next || self.is_gap(frame))
        })
    }

    fn is_gap(&self, frame: usize) -> bool {
        let next = self.kept.range(frame..).next();
        next.is_some() && self.kept.range(..frame).next_back().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(frame: usize) -> Picture {
        Picture {
            frame,
            width: 1024,
            height: 1024,
            rgba: vec![0; 4 << 20],
        }
    }

    fn asked(job: Option<Job>) -> Option<(usize, usize)> {
        match job {
            Some(Job::Show { from, to }) => Some((from, to)),
            _ => None,
        }
    }

    #[test]
    fn pictures_are_asked_for_once() {
        let mut pictures = Pictures::default();
        assert_eq!(asked(pictures.ask(0, 99)), Some((0, 24)));
        assert_eq!(asked(pictures.ask(0, 99)), None);
        assert_eq!(asked(pictures.ask(5, 99)), None);
    }

    #[test]
    fn playing_asks_for_more_before_it_runs_out() {
        let mut pictures = Pictures::default();
        pictures.ask(0, 99);
        for frame in 0..=24 {
            pictures.add(picture(frame), 0);
        }
        assert_eq!(asked(pictures.ask(10, 99)), None);
        assert_eq!(asked(pictures.ask(17, 99)), Some((25, 49)));
    }

    #[test]
    fn going_back_fetches_some_before_as_well() {
        let mut pictures = Pictures::default();
        pictures.ask(50, 99);
        assert_eq!(asked(pictures.ask(49, 99)), Some((37, 73)));
    }

    #[test]
    fn memory_is_limited_and_the_nearest_are_kept() {
        let mut pictures = Pictures::default();
        for frame in 0..200 {
            pictures.add(picture(frame), 150);
        }
        assert!(pictures.bytes <= BUDGET);
        assert!(pictures.get(150).is_some() && pictures.get(0).is_none());
    }

    #[test]
    fn a_frame_without_a_picture_is_not_asked_for_again_and_again() {
        let mut pictures = Pictures::default();
        pictures.ask(0, 30);
        for frame in (0..=24).filter(|f| *f != 3) {
            pictures.add(picture(frame), 0);
        }
        assert_eq!(asked(pictures.ask(0, 30)), None);
    }

    #[test]
    fn the_end_of_the_clip_is_respected() {
        let mut pictures = Pictures::default();
        assert_eq!(asked(pictures.ask(28, 30)), Some((28, 30)));
    }
}
