//! Bounces that the user has confirmed, which part the points into sides.

use super::Session;
use super::gaps::WAIT;
use tracker_core::project::MOST_BOUNCES;

const NOTHING_TO_PART: &str = "There are no points on both sides of this frame. Go to the frame \
     where it bounced.";

const TWICE: &str = "This bounce is marked already.";

const TOO_MANY: &str = "There are too many bounces. Remove some of them first.";

impl Session {
    /// The object bounced about here. Speeds are worked out on each side alone from now
    /// on. Gives the first frame after the bounce, which the points decide.
    pub fn add_bounce(&mut self) -> Result<usize, String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        let analysis = self.analysis();
        if analysis.is_split(self.frame.saturating_sub(1), self.frame) {
            return Err(TWICE.into());
        }
        let at = analysis.bounce_near(self.frame).ok_or(NOTHING_TO_PART)?;
        if analysis.bounces.contains(&at) {
            return Err(TWICE.into());
        }
        if self.object().bounces.len() >= MOST_BOUNCES {
            return Err(TOO_MANY.into());
        }
        let object = self.object;
        self.edit("bounce", |p| {
            p.objects[object].bounces.insert(at);
        });
        Ok(at)
    }

    /// It did not bounce there after all.
    pub fn remove_bounce(&mut self, at: usize) {
        let object = self.object;
        if self.is_settled() {
            self.edit("bounce", |p| {
                p.objects[object].bounces.remove(&at);
            });
        }
    }

    /// The point before each bounce and the one after it, by frame.
    pub fn bounces(&self) -> Vec<(usize, usize)> {
        let rows = &self.analysis().rows;
        let beside = |bounce: &usize| {
            let after = rows.partition_point(|row| row.frame < *bounce);
            Some((
                rows.get(after.checked_sub(1)?)?.frame,
                rows.get(after)?.frame,
            ))
        };
        self.analysis().bounces.iter().filter_map(beside).collect()
    }

    /// The same by their times on the graph.
    pub fn bounce_times(&self) -> Vec<(f64, f64)> {
        let time = |frame| self.analysis().row(frame).map(|row| row.state.time);
        let bounces = self.bounces().into_iter();
        let times = bounces.filter_map(|(before, after)| Some((time(before)?, time(after)?)));
        times.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{opened, tracked};
    use tracker_core::project::TrackedObject;

    /// Hits something at frame 30 and comes straight back.
    fn session(points: usize) -> Session {
        let mut opened = opened();
        let mut ball = TrackedObject::new("Ball");
        let mark = |n: usize| {
            let mut mark = tracked(n, 0, 0);
            mark.pixel.x = 100.0 + 2.5 * n.abs_diff(30) as f64;
            (n, mark)
        };
        ball.marks = (0..points).map(mark).collect();
        opened.project.objects.push(ball);
        Session::new(opened)
    }

    fn speed(session: &Session, frame: usize) -> f64 {
        session.analysis().rows[frame]
            .state
            .velocity
            .unwrap()
            .x
            .value
    }

    #[test]
    fn a_marked_bounce_gives_each_side_its_own_speed() {
        let mut session = session(60);
        let before = session.project().clone();
        assert!(speed(&session, 29).abs() < 100.0);
        session.show(31);
        let at = session.add_bounce().unwrap();
        assert!([30, 31].contains(&at), "{at}");
        assert_eq!(session.bounces(), [(at - 1, at)]);
        for (frame, truth) in [(28, -150.0), (29, -150.0), (31, 150.0), (32, 150.0)] {
            assert!((speed(&session, frame) - truth).abs() < 1.0, "{frame}");
        }
        assert!(session.add_bounce().is_err());
        let marked = session.project().clone();
        session.undo();
        assert_eq!(session.project(), &before);
        session.redo();
        assert_eq!(session.project(), &marked);
        session.remove_bounce(at);
        assert_eq!(session.project(), &before);
    }

    #[test]
    fn a_bounce_away_from_the_points_is_refused() {
        let mut session = session(40);
        session.show(59);
        let before = session.project().clone();
        assert_eq!(session.add_bounce(), Err(NOTHING_TO_PART.into()));
        assert_eq!(session.project(), &before);
    }
}
