//! Which points of each object are drawn on the video. A tool may say so for any object, and
//! this keeps what the tools have said.

use super::{Aim, Listed, Session};
use std::collections::BTreeMap;
use tracker_core::project::Mark;
use tracker_core::trail::{Reach, Trail};

/// How the window draws a track that nothing is said about: every point, and no more.
pub const USUAL: Trail = Trail {
    reach: Reach::Whole,
    is_joined: false,
    labels: None,
};

/// Points of an object that stay in sight while it is being marked, so that a click shows
/// what it did.
const FEW: usize = 3;

impl Session {
    /// How to draw the objects with these numbers. If one comes twice, the first counts.
    pub fn set_trails(&mut self, trails: Vec<(u32, Trail)>) {
        let last_first = trails.into_iter().rev();
        self.tools.trails = last_first.collect::<BTreeMap<_, _>>();
    }

    /// What was said about this object, if anything was.
    pub fn trail_wanted(&self, object: &Listed) -> Option<Trail> {
        self.tools.trails.get(&object.number).copied()
    }

    /// How the video draws this object now.
    pub fn trail(&self, object: &Listed) -> Trail {
        let mut trail = self.trail_wanted(object).unwrap_or(USUAL);
        let aim = self.aim();
        let is_marked = matches!(aim, Aim::Object(_) | Aim::Outline | Aim::Circle);
        if object.place == self.object
            && (is_marked || !self.is_settled())
            && matches!(trail.reach, Reach::Nothing | Reach::Now)
        {
            trail.reach = Reach::Last(FEW);
        }
        trail
    }

    /// How many places of an object are still to be checked, if some of them are out of sight
    /// while a frame is on show.
    pub fn checks_out_of_sight(&self, object: &Listed, now: usize) -> Option<usize> {
        let to_check = self.project().to_check(object.place);
        let marks = &self.project().objects[object.place].marks;
        let frames = self.trail(object).reach.frames(marks, now);
        // In their own order, so that only the ends need a look.
        let ends = [*to_check.first()?, *to_check.last()?];
        let is_seen = |frame: &usize| frames.as_ref().is_some_and(|f| f.contains(frame));
        (!ends.iter().all(is_seen)).then_some(to_check.len())
    }

    /// The places of an object that can be seen while a frame is on show.
    pub(super) fn seen<'a>(
        &self,
        object: &Listed,
        marks: &'a BTreeMap<usize, Mark>,
        now: usize,
    ) -> impl Iterator<Item = &'a Mark> {
        let frames = self.trail(object).reach.frames(marks, now);
        let frames = frames.or_else(|| self.is_to_check(object, now).then_some(now..=now));
        let seen = frames.into_iter().flat_map(|frames| marks.range(frames));
        seen.map(|(_, mark)| mark)
    }

    /// Whether the place in this frame is still to be checked. Then it is drawn while that
    /// is on show, whatever was chosen.
    pub fn is_to_check(&self, object: &Listed, frame: usize) -> bool {
        let to_check = self.project().to_check(object.place);
        to_check.binary_search(&frame).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Tool;
    use crate::model::testing::{followed, place};

    fn only(reach: Reach) -> Trail {
        Trail { reach, ..USUAL }
    }

    #[test]
    fn the_first_that_says_something_counts() {
        let mut session = followed(0..0);
        let ball = session.chosen_object().clone();
        assert_eq!(session.trail_wanted(&ball), None);
        assert_eq!(session.trail(&ball), USUAL);
        let number = ball.number;
        let (now, last) = (only(Reach::Now), only(Reach::Last(9)));
        session.set_trails(vec![(number, now), (number + 1, last), (number, last)]);
        assert_eq!(session.trail(&ball), now);
        session.set_trails(Vec::new());
        assert_eq!(session.trail(&ball), USUAL);
    }

    #[test]
    fn a_click_that_marks_can_be_seen_whatever_was_chosen() {
        let mut session = followed(0..0);
        let ball = session.chosen_object().clone();
        for (chosen, marking) in [
            (Reach::Nothing, Reach::Last(FEW)),
            (Reach::Now, Reach::Last(FEW)),
            (Reach::Last(2), Reach::Last(2)),
            (Reach::UpToNow, Reach::UpToNow),
        ] {
            session.set_trails(vec![(ball.number, only(chosen))]);
            session.use_tool(None);
            assert_eq!(session.trail(&ball).reach, chosen);
            session.use_tool(Some(Tool::Mark));
            assert_eq!(session.trail(&ball).reach, marking);
        }
    }

    #[test]
    fn only_a_point_that_can_be_seen_can_be_clicked() {
        let mut session = followed(0..0);
        session.add_object();
        session.use_tool(None);
        let ball = session.objects()[0].clone();
        let choose = |session: &mut Session| {
            session.choose_object(1);
            session.use_tool(None);
            session.show(10);
            session.choose_object_at(place(30), 5.0);
            session.chosen_object().place
        };
        assert_eq!(choose(&mut session), 0);
        session.set_trails(vec![(ball.number, only(Reach::UpToNow))]);
        assert_eq!(choose(&mut session), 1);
        session.choose_object_at(place(9), 2.0);
        assert_eq!(session.chosen_object().place, 0);
    }
}
