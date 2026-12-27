//! Pictures kept ready to show, and which to ask for next.

use super::{Clip, Job, Picture, Session};
use std::collections::{BTreeMap, BTreeSet};
use tracker_core::image::Yuv;

/// Memory to spend on the video's own pictures, in bytes.
const BUDGET: usize = 256 << 20;

/// Ask for more when fewer than this many are ready after the one shown.
const NEEDED: usize = 8;

/// Pictures asked for at a time, and how many of them come before the one wanted
/// when moving backwards.
const BATCH: usize = 24;
const BEHIND: usize = 12;

#[derive(Clone, Debug)]
pub struct Pictures {
    /// Memory to spend on them, in bytes.
    budget: usize,
    kept: BTreeMap<usize, Picture>,
    bytes: usize,
    /// Frames that were asked for and never came, as in a damaged clip.
    absent: BTreeSet<usize>,
    /// What was last asked for, until all of it that can come has come. A new
    /// request replaces it.
    asked: Option<Asked>,
    /// Counts requests, to tell the end of one from the end of another.
    requests: u64,
}

#[derive(Clone, Debug)]
struct Asked {
    request: u64,
    /// Frames that have not come yet.
    awaited: BTreeSet<usize>,
}

impl Default for Pictures {
    fn default() -> Self {
        Self::holding(BUDGET)
    }
}

impl Pictures {
    /// None yet, and never more than this many bytes of them.
    pub fn holding(budget: usize) -> Self {
        Self {
            budget,
            kept: BTreeMap::new(),
            bytes: 0,
            absent: BTreeSet::new(),
            asked: None,
            requests: 0,
        }
    }

    /// Forget them all, as others are wanted. Returns the number of the last request for
    /// these.
    pub fn start_again(&mut self) -> u64 {
        let requests = self.requests;
        *self = Self {
            requests,
            ..Self::holding(self.budget)
        };
        requests
    }

    /// Whether this one was asked for and may still come.
    pub fn awaits(&self, frame: usize) -> bool {
        let asked = self.asked.as_ref();
        asked.is_some_and(|asked| asked.awaited.contains(&frame))
    }

    pub fn get(&self, frame: usize) -> Option<&Picture> {
        self.kept.get(&frame)
    }

    /// Whether the clip has no picture for this frame, so waiting for it is no use.
    pub fn has_none(&self, frame: usize) -> bool {
        self.absent.contains(&frame)
    }

    /// The latest picture kept from `after` up to `frame`, for showing progress
    /// when pictures come slower than points.
    pub fn latest(&self, after: usize, frame: usize) -> Option<&Picture> {
        let range = after.min(frame)..=frame;
        self.kept.range(range).next_back().map(|(_, p)| p)
    }

    /// Keep a picture, and drop those furthest from `shown` if there are too many.
    pub fn add(&mut self, picture: Picture, shown: usize) {
        let frame = picture.frame;
        if let Some(asked) = &mut self.asked {
            asked.awaited.remove(&frame);
        }
        self.absent.remove(&frame);
        self.bytes += picture.image.data.len();
        if let Some(old) = self.kept.insert(frame, picture) {
            self.bytes -= old.image.data.len();
        }
        while self.bytes > self.budget && self.kept.len() > 1 {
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
                self.bytes -= dropped.image.data.len();
            }
        }
    }

    /// A request is done, so what has not come by now cannot be shown. Only then, as
    /// a late picture from the request before says nothing about this one.
    pub fn done(&mut self, request: u64) {
        if let Some(asked) = self.asked.take_if(|asked| asked.request == request) {
            let kept = &self.kept;
            let never = asked.awaited.into_iter().filter(|f| !kept.contains_key(f));
            self.absent.extend(never);
        }
    }

    /// What to ask for next, if anything. While an object is being followed, that
    /// brings the pictures.
    pub fn next(&mut self, session: &Session) -> Option<Job> {
        if session.is_following() {
            self.give_up_waiting();
            return None;
        }
        self.ask(session.frame(), &session.clip)
    }

    /// Expect nothing more of what was asked for. Following takes the place of
    /// showing, so the rest of it will not come.
    /// Returns whether there was anything.
    pub fn give_up_waiting(&mut self) -> bool {
        self.asked.take().is_some()
    }

    /// What to ask for so that `frame` and those after it are ready. Nothing if
    /// they are here, on their way, or cannot be shown.
    pub(super) fn ask(&mut self, frame: usize, clip: &Clip) -> Option<Job> {
        let bytes = Yuv::byte_len(clip.width, clip.height).max(1);
        // The nearest are kept, on both sides alike. Asking for one that has to go
        // again at once would never end.
        let reach = (self.budget / bytes).saturating_sub(1) / 2;
        let end = (frame + reach).min(clip.last());
        let missing = (frame..=(frame + NEEDED).min(end))
            .find(|f| !self.kept.contains_key(f) && !self.absent.contains(f) && !self.awaits(*f))?;
        // Having the next one but not this means moving backwards.
        let backwards = missing == frame && self.kept.contains_key(&(frame + 1));
        let from = if backwards {
            frame.saturating_sub(BEHIND.min(reach))
        } else {
            missing
        };
        let to = (missing + BATCH).min(end);
        self.requests += 1;
        let request = self.requests;
        self.asked = Some(Asked {
            request,
            awaited: (from..=to).collect(),
        });
        Some(Job::Show { request, from, to })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{circle, session};
    use tracker_core::geom::Point;

    /// A clip of 100 frames.
    fn clip(width: usize, height: usize) -> Clip {
        Clip {
            width,
            height,
            times: (0..100).map(f64::from).collect(),
            ..Clip::default()
        }
    }

    fn small() -> Clip {
        clip(4, 2)
    }

    fn picture(frame: usize, clip: &Clip) -> Picture {
        let (width, height) = (clip.width, clip.height);
        let data = vec![0; Yuv::byte_len(width, height)];
        let image = Yuv::new(width, height, data).unwrap().into();
        Picture { frame, image }
    }

    fn asked(job: Option<Job>) -> Option<(usize, usize)> {
        match job {
            Some(Job::Show { from, to, .. }) => Some((from, to)),
            _ => None,
        }
    }

    /// Deliver what is asked for, but for damaged frames, until nothing more is.
    /// Returns the number of requests it took.
    fn serve(pictures: &mut Pictures, frame: usize, clip: &Clip, damaged: &[usize]) -> usize {
        for count in 0..10 {
            let Some(Job::Show { request, from, to }) = pictures.ask(frame, clip) else {
                return count;
            };
            for f in (from..=to).filter(|f| !damaged.contains(f)) {
                pictures.add(picture(f, clip), frame);
            }
            pictures.done(request);
        }
        panic!("It keeps asking.");
    }

    #[test]
    fn pictures_are_asked_for_once() {
        let mut pictures = Pictures::default();
        assert_eq!(asked(pictures.ask(0, &small())), Some((0, 24)));
        assert_eq!(asked(pictures.ask(0, &small())), None);
        assert_eq!(asked(pictures.ask(5, &small())), None);
    }

    #[test]
    fn playing_asks_for_more_before_it_runs_out() {
        let mut pictures = Pictures::default();
        assert_eq!(serve(&mut pictures, 0, &small(), &[]), 1);
        assert_eq!(asked(pictures.ask(10, &small())), None);
        assert_eq!(asked(pictures.ask(17, &small())), Some((25, 49)));
    }

    #[test]
    fn going_back_fetches_some_before_as_well() {
        let mut pictures = Pictures::default();
        serve(&mut pictures, 50, &small(), &[]);
        assert_eq!(asked(pictures.ask(49, &small())), Some((37, 73)));
    }

    #[test]
    fn memory_is_limited_and_the_nearest_are_kept() {
        let mut pictures = Pictures::default();
        let clip = clip(1920, 1080);
        for frame in 0..200 {
            pictures.add(picture(frame, &clip), 150);
        }
        assert!(pictures.bytes <= BUDGET);
        assert!(pictures.get(150).is_some() && pictures.get(0).is_none());
    }

    #[test]
    fn frames_that_cannot_be_shown_are_not_asked_for_again() {
        for damaged in [&[0, 1, 2][..], &[3], &[20, 24], &[7, 8, 9, 30], &[98, 99]] {
            let mut pictures = Pictures::default();
            for frame in (0..100).chain((0..100).rev()) {
                serve(&mut pictures, frame, &small(), damaged);
                assert_eq!(pictures.get(frame).is_none(), damaged.contains(&frame));
                assert_eq!(pictures.has_none(frame), damaged.contains(&frame));
            }
        }
    }

    #[test]
    fn no_more_is_wanted_than_fits() {
        // HD, 4K, 8K, and one so large that only a single picture fits.
        for (width, height) in [(1920, 1080), (3840, 2160), (7680, 4320), (16384, 8192)] {
            let clip = clip(width, height);
            let mut pictures = Pictures::default();
            for frame in [0, 1, 40, 39, 38, 99, 0] {
                serve(&mut pictures, frame, &clip, &[]);
                assert!(pictures.get(frame).is_some(), "{width}: {frame}");
                assert!(pictures.bytes <= BUDGET);
            }
        }
    }

    #[test]
    fn following_brings_its_own_pictures() {
        let mut pictures = Pictures::default();
        let mut session = session();
        assert!(pictures.next(&session).is_some());
        session.skip_length();
        session.track(0, circle(Point::new(100.0, 300.0)));
        assert!(pictures.next(&session).is_none());
        session.follow_ended();
        // What was asked for before never came.
        assert_eq!(asked(pictures.next(&session)), Some((0, 24)));
    }

    #[test]
    fn frames_that_following_skipped_are_asked_for_again() {
        let mut pictures = Pictures::default();
        pictures.ask(0, &small());
        pictures.add(picture(0, &small()), 0);
        // A click in frame 0 is followed, and 1 to 9 were never delivered.
        pictures.give_up_waiting();
        for frame in 10..=20 {
            pictures.add(picture(frame, &small()), 10);
        }
        assert_eq!(asked(pictures.ask(0, &small())), Some((1, 25)));
    }

    #[test]
    fn the_end_of_an_old_request_says_nothing_about_a_new_one() {
        let mut pictures = Pictures::default();
        let Some(Job::Show { request, .. }) = pictures.ask(0, &small()) else {
            panic!();
        };
        pictures.give_up_waiting();
        pictures.ask(0, &small());
        pictures.done(request);
        assert!(!pictures.has_none(0));
    }

    #[test]
    fn a_late_picture_from_an_old_request_loses_no_others() {
        let mut pictures = Pictures::default();
        assert_eq!(asked(pictures.ask(50, &small())), Some((50, 74)));
        for frame in 50..55 {
            pictures.add(picture(frame, &small()), 50);
        }
        assert_eq!(asked(pictures.ask(49, &small())), Some((37, 73)));
        // Already on its way when the request was replaced.
        pictures.add(picture(55, &small()), 49);
        assert_eq!(asked(pictures.ask(0, &small())), Some((0, 24)));
        for frame in 37..=49 {
            assert!(!pictures.has_none(frame), "{frame}");
        }
    }

    #[test]
    fn a_picture_that_comes_after_all_is_shown() {
        let mut pictures = Pictures::default();
        serve(&mut pictures, 0, &small(), &[3]);
        assert!(pictures.has_none(3));
        // Following found it, and then a new request passes over it again.
        pictures.add(picture(3, &small()), 3);
        assert!(!pictures.has_none(3) && pictures.get(3).is_some());
        pictures.kept.remove(&2);
        serve(&mut pictures, 2, &small(), &[3]);
        assert!(!pictures.has_none(3) && pictures.get(2).is_some());
    }

    #[test]
    fn the_end_of_the_clip_is_respected() {
        let mut pictures = Pictures::default();
        assert_eq!(asked(pictures.ask(97, &small())), Some((97, 99)));
    }
}
