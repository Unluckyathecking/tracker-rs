//! What a student has to do to get a complete track of one clip.
//!
//! These rules were written before any clip was run with them.
//!
//! - The student starts at the frame that `plan.rs` clicks, and clicks where the object
//!   is known to be: the authors' own places, or the middle of the dataset's outline.
//!   Each click is off by a random amount, 5 % of the object's radius each way as a
//!   standard deviation and at least half a pixel. The seeds are fixed.
//! - No size is given, as the window asks for none.
//! - If outlines are offered, the student chooses one that fits by eye: its middle
//!   within a quarter of the radius, its size within a quarter. That is one more click.
//! - If nothing is found, or no outline offered fits, the student clicks once more. That
//!   is done only the first time in a clip. After it, that frame is marked by hand.
//! - When the program stops, the student clicks the object where it was first missed, as
//!   the window shows that frame. If it cannot be seen whole there, the student goes on
//!   to the next frame where it can.
//! - After two goes in a row that add nothing to the frame clicked, the student marks
//!   the next five places by hand and then tries again.
//! - By hand means one click for each place, at the spacing the window suggests: 25
//!   places a second, or every frame if there are fewer.
//! - Frames missed on the way are marked by hand at the end, until 95 % of the frames
//!   that show the object are covered. A place by hand covers the frames up to the next.
//! - The student does not notice a wrong place. Those are counted, not put right.
//!
//! Added after the first run, and shown beside the main count, whose rules are as they
//! were: a student who gives up after the first click that adds nothing, whether it was
//! refused or only the place clicked was kept, and marks all the rest by hand.

use crate::ask;
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};
use tracker_core::geom::Point;
use tracker_core::synth::Noise;
use tracker_core::track::Object;

/// What came of a click.
pub enum Answer {
    Nothing,
    Unclear(Vec<Object>),
    /// Each frame searched and the place found, the frame clicked first.
    Ran(Vec<(usize, Option<Point>)>),
}

/// Goes in a row that add nothing, before marking by hand for a while.
const PATIENCE: usize = 2;
const WHILE: usize = 5;

#[derive(Debug, Default, PartialEq)]
pub struct Work {
    pub clicks: usize,
    pub choices: usize,
    pub by_hand: usize,
    /// Times that the program lost the object while it could still be seen.
    pub stops: usize,
    /// Most places found from one click, without the one clicked.
    pub longest: usize,
    /// Every place kept, found or put by hand.
    pub track: BTreeMap<usize, Point>,
}

impl Work {
    pub fn total(&self) -> usize {
        self.clicks + self.choices + self.by_hand
    }
}

pub struct Student<'a, F> {
    known: &'a BTreeMap<usize, Point>,
    size: f64,
    every: usize,
    noise: Noise,
    follow: F,
    clicked_again: bool,
    gives_up: bool,
    covered: BTreeSet<usize>,
    work: Work,
}

impl<'a, F: FnMut(usize, Point, Option<f64>) -> Result<Answer>> Student<'a, F> {
    /// `follow` clicks a place in a frame, with the size if an outline was chosen.
    pub fn new(
        known: &'a BTreeMap<usize, Point>,
        size: f64,
        every: usize,
        seed: u64,
        follow: F,
    ) -> Self {
        Self {
            known,
            size,
            every,
            noise: Noise::new(seed),
            follow,
            clicked_again: false,
            gives_up: false,
            covered: BTreeSet::new(),
            work: Work::default(),
        }
    }

    /// Mark everything by hand after the first click that adds nothing.
    pub fn giving_up(self) -> Self {
        Self {
            clicked_again: true,
            gives_up: true,
            ..self
        }
    }

    pub fn finish(mut self) -> Result<Work> {
        let (mut next, mut idle) = (0, 0);
        while let Some((frame, at)) = self.known.range(next..).next().map(|(f, p)| (*f, *p)) {
            if self.gives_up && idle > 0 {
                self.mark(frame);
                next = frame + self.every;
                continue;
            }
            if idle >= PATIENCE {
                next = self.by_hand_for_a_while(frame);
                idle = 0;
                continue;
            }
            let (gained, on) = match self.try_following(frame, at)? {
                Some(run) => self.keep(frame, &run),
                None => {
                    self.mark(frame);
                    (0, frame + self.every)
                }
            };
            idle = if gained == 0 { idle + 1 } else { 0 };
            next = on;
        }
        self.fill_in();
        Ok(self.work)
    }

    fn aim(&mut self, at: Point) -> Point {
        let off = (0.05 * self.size).max(0.5);
        at + Point::new(self.noise.gaussian(), self.noise.gaussian()) * off
    }

    /// Click the object, and once more if that comes to nothing for the first time.
    fn try_following(
        &mut self,
        frame: usize,
        at: Point,
    ) -> Result<Option<Vec<(usize, Option<Point>)>>> {
        loop {
            let place = self.aim(at);
            self.work.clicks += 1;
            match (self.follow)(frame, place, None)? {
                Answer::Ran(run) => return Ok(Some(run)),
                Answer::Nothing => {}
                Answer::Unclear(offered) => {
                    if let Some(o) = ask::by_eye(&offered, at, self.size) {
                        self.work.choices += 1;
                        if let Answer::Ran(run) = (self.follow)(frame, o.centre, Some(o.radius))? {
                            return Ok(Some(run));
                        }
                    }
                }
            }
            if self.clicked_again {
                return Ok(None);
            }
            self.clicked_again = true;
        }
    }

    /// Keep what a run found. Says how many places it added to the one clicked, and
    /// where to go on: the first frame missed since the last find, or the end.
    fn keep(&mut self, clicked: usize, run: &[(usize, Option<Point>)]) -> (usize, usize) {
        let mut lost = None;
        let mut gained = 0;
        for (frame, found) in run {
            match found {
                Some(place) => {
                    self.work.track.insert(*frame, *place);
                    self.covered.insert(*frame);
                    gained += usize::from(*frame != clicked);
                    lost = None;
                }
                None => lost = lost.or(Some(*frame)),
            }
        }
        self.work.longest = self.work.longest.max(gained);
        let on = lost.unwrap_or(usize::MAX);
        self.work.stops += usize::from(self.known.range(on..).next().is_some());
        (gained, on)
    }

    fn mark(&mut self, frame: usize) {
        let place = self.aim(self.known[&frame]);
        self.work.by_hand += 1;
        self.work.track.insert(frame, place);
        self.covered.extend(frame..frame + self.every);
    }

    /// Says where to go on.
    fn by_hand_for_a_while(&mut self, from: usize) -> usize {
        let mut next = from;
        for _ in 0..WHILE {
            let Some((&frame, _)) = self.known.range(next..).next() else {
                break;
            };
            self.mark(frame);
            next = frame + self.every;
        }
        next
    }

    fn fill_in(&mut self) {
        loop {
            let mut open = self.known.keys().filter(|f| !self.covered.contains(f));
            let Some(&first) = open.next() else { return };
            if 20 * (1 + open.count()) <= self.known.len() {
                return;
            }
            self.mark(first);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An object that moves 10 pixels a frame, seen in frames 5 to 14.
    fn known() -> BTreeMap<usize, Point> {
        (5..15).map(|f| (f, place(f))).collect()
    }

    fn place(frame: usize) -> Point {
        Point::new(10.0 * frame as f64, 50.0)
    }

    /// Finds the next `many` frames, then misses ten.
    fn run(frame: usize, many: usize) -> Answer {
        let found = (frame..=frame + many).map(|f| (f, Some(place(f))));
        let missed = (frame + many + 1..frame + many + 11).map(|f| (f, None));
        Answer::Ran(found.chain(missed).collect())
    }

    fn outline(centre: Point, radius: f64) -> Object {
        Object {
            centre,
            radius,
            plane: 0,
        }
    }

    fn work(every: usize, follow: impl FnMut(usize, Point, Option<f64>) -> Result<Answer>) -> Work {
        Student::new(&known(), 20.0, every, 1, follow)
            .finish()
            .unwrap()
    }

    fn counts(w: &Work) -> [usize; 5] {
        [w.clicks, w.choices, w.by_hand, w.stops, w.longest]
    }

    #[test]
    fn one_click_is_enough_when_nothing_goes_wrong() {
        let w = work(1, |f, _, _| Ok(run(f, 20)));
        assert_eq!(counts(&w), [1, 0, 0, 0, 20]);
        // Lost only after it could no longer be seen, so that is no stop.
        assert_eq!(
            counts(&work(1, |f, _, _| Ok(run(f, 14 - f)))),
            [1, 0, 0, 0, 9]
        );
    }

    #[test]
    fn each_stop_costs_a_click_and_so_does_each_choice() {
        let w = work(1, |f, _, _| Ok(run(f, 3)));
        // Clicked at 5, 9 and 13.
        assert_eq!(counts(&w), [3, 0, 0, 2, 3]);
        let w = work(1, |f, _, size| {
            Ok(match size {
                None => Answer::Unclear(vec![
                    outline(place(f), 80.0),
                    outline(place(f) + Point::new(4.0, 0.0), 22.0),
                ]),
                Some(size) => {
                    assert_eq!(size, 22.0);
                    run(f, 3)
                }
            })
        });
        assert_eq!(counts(&w), [3, 3, 0, 2, 3]);
    }

    #[test]
    fn a_wrong_offer_is_never_taken() {
        let w = work(1, |f, _, size| {
            assert_eq!(size, None);
            Ok(Answer::Unclear(vec![outline(
                place(f) + Point::new(9.0, 0.0),
                20.0,
            )]))
        });
        // Twice in frame 5, once in 6, five by hand, once in 12 and 13, one by hand.
        assert_eq!(counts(&w), [5, 0, 10, 0, 0]);
        assert_eq!(w.track.len(), 10);
        assert!(w.track.iter().all(|(f, p)| p.distance(place(*f)) < 5.0));
    }

    #[test]
    fn runs_that_add_nothing_are_given_up_for_a_while() {
        let w = work(1, |f, _, _| Ok(run(f, 0)));
        // Clicked at 5 and 6, by hand to 11, clicked at 12 and 13, by hand at 14.
        assert_eq!(counts(&w), [4, 0, 6, 4, 0]);
        assert_eq!(w.total(), known().len());
    }

    #[test]
    fn one_who_gives_up_marks_the_rest_by_hand() {
        let work = |follow: fn(usize) -> Answer| {
            let known = known();
            let follow = |f, _, _| Ok(follow(f));
            let student = Student::new(&known, 20.0, 1, 1, follow).giving_up();
            student.finish().unwrap()
        };
        assert_eq!(counts(&work(|f| run(f, 20))), [1, 0, 0, 0, 20]);
        // Only the place clicked was kept, so nine are left.
        assert_eq!(counts(&work(|f| run(f, 0))), [1, 0, 9, 1, 0]);
        // Refused, so all ten are left.
        assert_eq!(counts(&work(|_| Answer::Nothing)), [1, 0, 10, 0, 0]);
        // Good up to 8, then nothing from 9 on.
        let w = work(|f| run(f, if f == 5 { 3 } else { 0 }));
        assert_eq!(counts(&w), [2, 0, 5, 2, 3]);
    }

    #[test]
    fn gaps_are_filled_by_hand_at_the_end() {
        let gap = |f: usize, _: Point, _: Option<f64>| {
            let found = (f..=14).map(|n| (n, (n != 8 && n != 9).then(|| place(n))));
            Ok(Answer::Ran(found.collect()))
        };
        assert_eq!(counts(&work(1, gap)), [1, 0, 2, 0, 7]);
        // One place by hand covers both when every second frame is marked.
        assert_eq!(counts(&work(2, gap)), [1, 0, 1, 0, 7]);
    }
}
