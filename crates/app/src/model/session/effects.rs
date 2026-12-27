//! What the tools make of the pictures on show, and whether the user sees that or the
//! original.

use super::Session;
use crate::model::changed::Changed;
use crate::model::{Edition, Effect, Job, Picture};

#[derive(Clone, Debug, Default)]
pub(super) struct Effects {
    all: Vec<Effect>,
    /// The user has asked for the original.
    are_aside: bool,
    pictures: Changed,
}

/// The picture with the effects on it.
#[derive(Clone, Copy, Debug)]
pub enum Painted<'a> {
    /// There are no effects to show.
    Not,
    Awaited,
    /// It cannot be made.
    Refused,
    Ready(&'a Picture, Edition),
}

impl Session {
    /// The effects of all tools, in the order in which they work.
    pub fn effects(&self) -> &[Effect] {
        &self.effects.all
    }

    /// Whoever has just changed them wants to see that, and not the original.
    pub fn set_effects(&mut self, all: Vec<Effect>) {
        if self.effects.all != all {
            self.effects.all = all;
            self.effects.are_aside = false;
        }
    }

    /// Show the video's own pictures, or the changed ones again.
    pub fn see_original(&mut self, is_wanted: bool) {
        self.effects.are_aside = is_wanted && !self.effects.all.is_empty();
    }

    pub fn sees_original(&self) -> bool {
        self.effects.are_aside
    }

    /// Whether the picture on show should have the effects.
    pub fn shows_effects(&self) -> bool {
        !(self.effects.all.is_empty() || self.effects.are_aside || self.needs_original())
    }

    /// Whether only the original will do. Following goes by that, so that is what there is to
    /// see meanwhile, and what it found can only be judged on that: some effects show an
    /// object where it was a little earlier.
    pub fn needs_original(&self) -> bool {
        self.is_following() || self.judges_what_was_found()
    }

    /// Whether the user is asked about the outline or the place on show. While the clip plays,
    /// the picture would only change back and forth.
    fn judges_what_was_found(&self) -> bool {
        let is_asked = self.can_check() && !self.is_playing();
        self.offered().is_some() || (is_asked && self.place_to_judge().is_some())
    }

    /// What there is to show of a frame with the effects.
    pub fn painting(&self, frame: usize) -> Painted<'_> {
        let pictures = &self.effects.pictures;
        if !self.shows_effects() {
            Painted::Not
        } else if let Some((picture, edition)) = pictures.get(frame) {
            Painted::Ready(picture, edition)
        } else if pictures.has_none(frame) {
            Painted::Refused
        } else {
            Painted::Awaited
        }
    }

    /// The next pictures to make, if any are wanted. `now` is a time in seconds.
    pub fn next_painting(&mut self, now: f64) -> Option<Job> {
        let is_seen = self.shows_effects();
        let Effects { all, pictures, .. } = &mut self.effects;
        pictures.next(all, is_seen, self.frame, &self.clip, now)
    }

    pub(in crate::model) fn painted(&mut self, request: u64, picture: Picture, has_gaps: bool) {
        let shown = self.frame;
        self.effects.pictures.add(request, picture, has_gaps, shown);
    }

    pub(in crate::model) fn all_painted(&mut self, request: u64) {
        self.effects.pictures.done(request);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{circle, session};
    use tracker_core::geom::Point;
    use tracker_core::image::Yuv;

    fn effect(settings: u8) -> Vec<Effect> {
        vec![Effect::new("lamp", &settings, || unreachable!())]
    }

    /// The number of the next request, the frame it begins with, and all its frames.
    fn asked(session: &mut Session) -> Option<(u64, usize, (usize, usize))> {
        asked_at(session, 0.0)
    }

    fn asked_at(session: &mut Session, now: f64) -> Option<(u64, usize, (usize, usize))> {
        match session.next_painting(now)? {
            Job::Paint {
                request,
                first,
                from,
                to,
                ..
            } => Some((request, first, (from, to))),
            other => panic!("{other:?}"),
        }
    }

    fn deliver(session: &mut Session, request: u64, frame: usize) {
        let (width, height) = (session.clip.width, session.clip.height);
        let data = vec![0; Yuv::byte_len(width, height)];
        let image = Yuv::new(width, height, data).unwrap();
        session.painted(
            request,
            Picture {
                frame,
                image: image.into(),
            },
            false,
        );
    }

    fn edition(session: &Session, frame: usize) -> Option<Edition> {
        match session.painting(frame) {
            Painted::Ready(picture, edition) => {
                assert_eq!(picture.frame, frame);
                Some(edition)
            }
            _ => None,
        }
    }

    #[test]
    fn a_new_effect_is_shown_even_if_the_original_was() {
        let mut session = session();
        session.see_original(true);
        assert!(!session.sees_original(), "there is nothing else to see");
        session.set_effects(effect(1));
        session.see_original(true);
        assert!(!session.shows_effects());
        session.set_effects(effect(1));
        assert!(session.sees_original(), "nothing has changed");
        session.set_effects(effect(2));
        assert!(session.shows_effects());
    }

    #[test]
    fn while_an_object_is_followed_the_original_is_on_show() {
        let mut session = session();
        session.set_effects(effect(1));
        session.skip_length();
        session.track(0, circle(Point::new(100.0, 300.0)));
        assert!(!session.shows_effects());
        assert_eq!(asked(&mut session), None);
        session.follow_ended();
        assert!(session.shows_effects() && asked(&mut session).is_some());
    }

    #[test]
    fn nothing_is_asked_for_without_effects() {
        let mut session = session();
        assert_eq!(asked(&mut session), None);
        session.set_effects(effect(1));
        assert!(asked(&mut session).is_some());
        session.set_effects(Vec::new());
        assert_eq!(session.next_painting(0.0), Some(Job::StopPainting));
        assert_eq!(session.next_painting(0.0), None);
    }

    #[test]
    fn a_dragged_slider_shows_a_picture_at_every_stage() {
        let mut session = session();
        session.set_effects(effect(1));
        let (first, frame, _) = asked(&mut session).unwrap();
        for settings in 2..5 {
            session.set_effects(effect(settings));
            assert_eq!(asked(&mut session), None, "{settings}");
        }
        deliver(&mut session, first, frame);
        assert_eq!(edition(&session, frame), Some(Edition::Changed(1)));
        let (second, _, _) = asked(&mut session).unwrap();
        // One of the first request that is late has other settings.
        deliver(&mut session, first, frame);
        assert_eq!(edition(&session, frame), None);
        deliver(&mut session, second, frame);
        assert_eq!(edition(&session, frame), Some(Edition::Changed(2)));
    }

    #[test]
    fn another_frame_does_not_wait_for_the_one_before() {
        let mut session = session();
        session.set_effects(effect(1));
        assert!(asked(&mut session).is_some());
        session.show(50);
        session.set_effects(effect(2));
        assert_eq!(asked(&mut session).unwrap().1, 50);
    }

    #[test]
    fn going_back_makes_the_wanted_one_first_and_none_twice() {
        let mut session = session();
        session.set_effects(effect(1));
        session.show(30);
        let (request, first, (from, to)) = asked(&mut session).unwrap();
        assert_eq!((first, from), (30, 30));
        for frame in from..=to {
            deliver(&mut session, request, frame);
        }
        session.all_painted(request);
        session.show(29);
        let (_, first, frames) = asked(&mut session).unwrap();
        assert_eq!((first, frames), (29, (17, 29)));
    }

    #[test]
    fn a_picture_that_cannot_be_made_is_not_waited_for() {
        let mut session = session();
        session.set_effects(effect(1));
        let (request, frame, _) = asked(&mut session).unwrap();
        assert!(matches!(session.painting(frame), Painted::Awaited));
        session.all_painted(request);
        assert!(matches!(session.painting(frame), Painted::Refused));
        // With other settings it may be possible.
        session.set_effects(effect(2));
        assert!(asked(&mut session).is_some());
        assert!(matches!(session.painting(frame), Painted::Awaited));
    }

    #[test]
    fn looking_at_the_original_keeps_what_is_ready_and_makes_no_more() {
        let mut session = session();
        session.set_effects(effect(1));
        let (request, frame, _) = asked(&mut session).unwrap();
        deliver(&mut session, request, frame);
        session.see_original(true);
        assert!(matches!(session.painting(frame), Painted::Not));
        session.show(50);
        assert_eq!(session.next_painting(0.0), Some(Job::PausePainting));
        assert_eq!(asked(&mut session), None);
        session.see_original(false);
        assert!(edition(&session, frame).is_some());
        assert_eq!(asked(&mut session).unwrap().1, 50);
    }

    #[test]
    fn other_settings_do_not_wait_long_for_a_slow_picture() {
        let mut session = session();
        session.set_effects(effect(1));
        let (slow, frame, _) = asked_at(&mut session, 10.0).unwrap();
        session.set_effects(effect(2));
        assert_eq!(asked_at(&mut session, 10.9), None);
        let (next, now, _) = asked_at(&mut session, 11.1).unwrap();
        assert_eq!(now, frame);
        // The slow one has the old settings.
        deliver(&mut session, slow, frame);
        assert_eq!(edition(&session, frame), None);
        deliver(&mut session, next, frame);
        assert!(edition(&session, frame).is_some());
    }

    #[test]
    fn what_is_not_seen_is_not_made_any_more() {
        let mut session = session();
        session.set_effects(effect(1));
        assert!(asked(&mut session).is_some());
        session.see_original(true);
        assert_eq!(session.next_painting(0.0), Some(Job::PausePainting));
        assert_eq!(session.next_painting(0.0), None);
        session.see_original(false);
        let (request, frame, _) = asked(&mut session).unwrap();
        session.all_painted(request);
        assert!(matches!(session.painting(frame), Painted::Refused));

        session.set_effects(effect(2));
        assert!(asked(&mut session).is_some());
        session.skip_length();
        session.track(0, circle(Point::new(100.0, 300.0)));
        assert_eq!(session.next_painting(0.0), Some(Job::PausePainting));
        session.follow_ended();
        assert!(asked(&mut session).is_some());
    }

    #[test]
    fn a_picture_with_gaps_is_told_from_a_whole_one() {
        let mut session = session();
        session.set_effects(effect(1));
        let (request, frame, _) = asked(&mut session).unwrap();
        let image = Yuv::new(2, 2, vec![0; 6]).unwrap();
        session.painted(
            request,
            Picture {
                frame,
                image: image.into(),
            },
            true,
        );
        assert_eq!(edition(&session, frame), Some(Edition::WithGaps(1)));
        session.set_effects(effect(2));
        let (request, _, _) = asked(&mut session).unwrap();
        deliver(&mut session, request, frame);
        assert_eq!(edition(&session, frame), Some(Edition::Changed(2)));
    }
}
