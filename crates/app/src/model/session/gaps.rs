//! Gaps between points, and the ones that the user wants estimates in.

use super::{Remark, Session};
use tracker_core::analysis::{Analysis, Estimate, Estimates, Gap};
use tracker_core::project::{Project, TrackedObject};

/// Gaps to work on at once. The numbers come from a file, and each takes a while.
pub const MOST_GAPS: usize = 50;

const TOO_MANY: &str = "There are estimates in too many gaps. Remove some of them first.";

const WAIT: &str = "Wait until tracking has finished, or stop it first.";

/// A gap that the user wants filled, and what came of it.
#[derive(Clone, Debug)]
pub(super) struct Asked {
    gap: Gap,
    found: Result<Estimates, String>,
}

/// Estimate the gaps that the user has asked for and that are still there.
pub(super) fn asked(
    project: &Project,
    object: &TrackedObject,
    analysis: &Analysis,
    time: impl Fn(usize) -> f64,
) -> Vec<Asked> {
    let gaps = analysis.gaps.iter();
    let wanted = gaps.filter(|gap| object.filled.get(&gap.after) == Some(&gap.before));
    let found = wanted.enumerate().map(|(n, gap)| Asked {
        gap: *gap,
        found: if n < MOST_GAPS {
            analysis.estimate(project, object, gap, &time)
        } else {
            Err(TOO_MANY.into())
        },
    });
    found.collect()
}

/// Such as `Frame 20` or `Frames 10 to 12`.
pub fn name_of(gap: &Gap) -> String {
    let Gap { first, last, .. } = *gap;
    match gap.missing {
        1 => format!("Frame {first}"),
        n if n == last - first + 1 => format!("Frames {first} to {last}"),
        n => format!("{n} of the frames {first} to {last}"),
    }
}

impl Session {
    /// What came of estimating this gap, if the user has asked for that.
    pub fn estimates_in(&self, gap: &Gap) -> Option<&Result<Estimates, String>> {
        let asked = self.worked.asked.iter().find(|asked| asked.gap == *gap);
        asked.map(|asked| &asked.found)
    }

    /// Every estimate on show. None of them is a measurement.
    pub fn estimates(&self) -> impl Iterator<Item = &Estimate> {
        let found = self
            .worked
            .asked
            .iter()
            .filter_map(|a| a.found.as_ref().ok());
        found.flat_map(|found| &found.points)
    }

    /// Fill a gap with estimates, or say why that is not safe and change nothing.
    pub fn fill(&mut self, gap: &Gap) -> Result<(), String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        if self.worked.asked.len() >= MOST_GAPS {
            return Err(TOO_MANY.into());
        }
        let time = |frame| self.clip.time(frame);
        self.analysis()
            .estimate(self.project(), self.object(), gap, time)?;
        let object = self.object;
        self.edit("estimated points", |p| {
            p.objects[object].filled.insert(gap.after, gap.before);
        });
        Ok(())
    }

    /// Leave a gap empty again.
    pub fn empty(&mut self, gap: &Gap) {
        let object = self.object;
        if self.is_settled() {
            self.edit("estimated points", |p| {
                p.objects[object].filled.remove(&gap.after);
            });
        }
    }

    /// Times on the graph of the points before and after each gap.
    pub fn gap_times(&self) -> Vec<(f64, f64)> {
        let rows = &self.analysis().rows;
        let gaps = &self.analysis().gaps;
        let time = |frame| {
            let at = rows.binary_search_by_key(&frame, |row| row.frame).ok()?;
            Some(rows[at].state.time)
        };
        let times = |gap: &Gap| Some((time(gap.after)?, time(gap.before)?));
        gaps.iter().filter_map(times).collect()
    }

    /// What to know about the estimates on show.
    pub(super) fn about_estimates(&self) -> impl Iterator<Item = Remark> {
        self.worked.asked.iter().filter_map(|asked| {
            let found = asked.found.as_ref().ok()?;
            Some(Remark {
                text: format!("{}: {}", name_of(&asked.gap), found.warning),
                is_warning: found.is_doubtful,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{opened, tracked};
    use tracker_core::analysis::Quantity;
    use tracker_core::synth::Noise;

    /// Followed through the whole clip, but not found in these frames.
    fn without(missing: &[usize]) -> Session {
        let mut opened = opened();
        let mut ball = TrackedObject::new("Ball");
        let there = (0..opened.clip.times.len()).filter(|n| !missing.contains(n));
        ball.marks = there.map(|n| (n, tracked(n, 0, 0))).collect();
        opened.project.objects.push(ball);
        Session::new(opened)
    }

    #[test]
    fn a_gap_is_filled_only_when_asked_for_and_can_be_emptied() {
        let mut session = without(&[20, 21, 30]);
        let [gap, other] = session.analysis().gaps[..] else {
            panic!("{:?}", session.analysis().gaps);
        };
        assert_eq!(
            (name_of(&gap), name_of(&other)),
            ("Frames 20 to 21".into(), "Frame 30".into())
        );
        assert_eq!(session.estimates().count(), 0);
        let before = session.project().clone();

        session.fill(&gap).unwrap();
        let frames =
            |session: &Session| -> Vec<usize> { session.estimates().map(|e| e.frame).collect() };
        assert_eq!(frames(&session), [20, 21]);
        assert!(session.estimates_in(&other).is_none());
        assert!(session.is_unsaved());
        session.undo();
        assert_eq!(session.project(), &before);
        assert!(frames(&session).is_empty());
        session.redo();
        assert_eq!(frames(&session), [20, 21]);
        session.empty(&gap);
        assert_eq!(session.project(), &before);
    }

    /// It holds frames that nobody has agreed to fill.
    #[test]
    fn a_gap_that_has_grown_has_to_be_asked_for_again() {
        for beside in [19, 22] {
            let mut session = without(&[20, 21]);
            let gap = session.analysis().gaps[0];
            session.fill(&gap).unwrap();
            session.show(beside);
            session.remove_point();
            assert_eq!(session.analysis().gaps[0].missing, 3);
            assert_eq!(session.estimates().count(), 0, "{beside}");
            session.undo();
            assert_eq!(session.estimates().count(), 2);
        }
    }

    /// In a small window only the first one is in sight.
    #[test]
    fn the_first_warning_is_about_estimates_that_may_be_far_out() {
        let doubtful = |seed| {
            let mut session = without(&[20, 21]);
            let mut rng = Noise::new(seed);
            session.edit("noise", |p| {
                for mark in p.objects[0].marks.values_mut() {
                    mark.pixel.x += 2.0 * rng.gaussian();
                    mark.pixel.y += 2.0 * rng.gaussian();
                }
            });
            let gap = session.analysis().gaps[0];
            session.fill(&gap).ok()?;
            let found = session.estimates_in(&gap)?.as_ref().ok()?;
            found.is_doubtful.then_some(session)
        };
        let session = (0..50).find_map(doubtful).expect("one that is too rough");
        let remarks = session.remarks();
        assert!(remarks[0].is_warning && remarks[0].text.contains("only a guess"));
        assert!(remarks[1].is_warning, "{remarks:?}");
    }

    /// Its frames are those that were agreed to, but the estimates have to follow the
    /// places beside it.
    #[test]
    fn a_change_to_the_places_beside_a_gap_changes_its_estimates_too() {
        let mut session = without(&[20, 21]);
        let gap = session.analysis().gaps[0];
        session.fill(&gap).unwrap();
        let first = |session: &Session| session.estimates().next().copied();
        let before = first(&session).unwrap();

        // Followed again, and not checked since.
        session.edit("doubt", |p| p.objects[0].to_check = [19, 22].into());
        assert_eq!(first(&session), None);
        let why = session.estimates_in(&gap).unwrap().as_ref().unwrap_err();
        assert!(why.contains("nobody has checked them"), "{why}");
        session.edit("check", |p| p.confirm(0, &[19, 22]));
        assert_eq!(first(&session), Some(before));

        session.edit("move", |p| {
            for (frame, mark) in &mut p.objects[0].marks {
                mark.pixel.y += 0.1 * *frame as f64;
            }
        });
        assert_ne!(first(&session).unwrap().pixel, before.pixel);
        // Put by hand, so it no longer shares the error of the click.
        session.edit("place", |p| {
            p.objects[0].marks.get_mut(&19).unwrap().run = None;
        });
        assert_eq!(first(&session), None);
    }

    /// The numbers, the curve and the table are those of the measured points.
    #[test]
    fn estimates_change_no_result() {
        let mut session = without(&[20, 21, 30]);
        session.set_curve(Some(tracker_core::fit::Model::Parabola));
        let (analysis, table) = (session.analysis().clone(), session.table_text());
        let fit = format!("{:?}", session.fit());
        for gap in analysis.gaps.clone() {
            session.fill(&gap).unwrap();
        }
        assert_eq!(session.estimates().count(), 3);
        assert_eq!(session.analysis(), &analysis);
        assert_eq!(session.table_text(), table);
        assert_eq!(format!("{:?}", session.fit()), fit);
        let estimate = session.estimates().next().unwrap();
        assert!(
            session
                .analysis()
                .estimated(estimate, Quantity::Y)
                .is_some()
        );
    }

    #[test]
    fn a_gap_that_is_not_safe_to_fill_changes_nothing() {
        let mut session = without(&[2, 3]);
        let before = session.project().clone();
        let gap = session.analysis().gaps[0];
        assert!(session.fill(&gap).unwrap_err().contains("at least 6"));
        assert_eq!(session.project(), &before);
        assert!(!session.is_unsaved());
    }

    /// A frame named in the file, where no gap follows.
    #[test]
    fn a_gap_that_is_not_there_is_ignored() {
        let mut opened = opened();
        let mut ball = TrackedObject::new("Ball");
        ball.marks = (0..30).map(|n| (n, tracked(n, 0, 0))).collect();
        ball.filled = (0..59).map(|n| (n, n + 1)).collect();
        opened.project.objects.push(ball);
        assert_eq!(Session::new(opened).estimates().count(), 0);
    }

    /// From a file with far more gaps than anybody would fill.
    #[test]
    fn only_so_many_gaps_are_estimated() {
        let mut opened = opened();
        let frames = 10 * MOST_GAPS;
        opened.clip.times = (0..frames).map(|n| n as f64 / 60.0).collect();
        opened.project.clip.frames = frames;
        let mut ball = TrackedObject::new("Ball");
        // The first gap has enough points before it.
        let there = (0..frames).filter(|n| n % 7 != 3 || *n < 7);
        ball.marks = there.map(|n| (n, tracked(n, 0, 0))).collect();
        ball.filled = (0..frames - 2).map(|n| (n, n + 2)).collect();
        opened.project.objects.push(ball);
        let session = Session::new(opened);
        assert!(session.analysis().gaps.len() > MOST_GAPS);
        assert_eq!(session.worked.asked.len(), session.analysis().gaps.len());
        assert_eq!(session.estimates().count(), MOST_GAPS);
        let last = session.analysis().gaps.last().unwrap();
        assert_eq!(session.estimates_in(last), Some(&Err(TOO_MANY.into())));
    }
}
