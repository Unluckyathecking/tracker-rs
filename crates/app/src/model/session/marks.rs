//! Following the object, and points put by hand.

use super::{Aim, Session, Step, Tool};
use crate::model::Job;
use tracker_core::follow::{self, Target};
use tracker_core::geom::Point;
use tracker_core::project::{Mark, Project};
use tracker_core::track::Miss;

/// Size given to a point put by hand when no tracked one is near.
const USUAL_RADIUS: f64 = 12.0;

/// A run under way.
#[derive(Clone, Copy, Debug)]
pub(super) struct Following {
    /// Whether the object has been found where it was clicked.
    begun: bool,
    /// Where it was first missed, if it has not been found since.
    lost: Option<Trouble>,
}

/// Where and why tracking stopped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trouble {
    pub frame: usize,
    pub why: Miss,
}

impl Session {
    /// Whether a run is under way.
    pub fn is_following(&self) -> bool {
        self.following.is_some()
    }

    pub fn trouble(&self) -> Option<Trouble> {
        self.trouble
    }

    /// The video was clicked while showing `frame`.
    pub fn click(&mut self, frame: usize, at: Point) {
        match self.aim() {
            Aim::Follow => self.follow(frame, Target { at, radius: None }),
            Aim::Place => self.place(frame, at),
            Aim::Length | Aim::Nothing => {}
        }
    }

    /// Track again from the first point with the ring made this size.
    pub fn resize(&mut self, radius: f64) {
        let first = self.project().marks.first_key_value();
        if let Some((frame, mark)) = first.map(|(f, m)| (*f, *m)) {
            let target = Target {
                at: mark.pixel,
                radius: Some(radius),
            };
            self.follow(frame, target);
        }
    }

    fn follow(&mut self, start: usize, target: Target) {
        self.pause();
        self.following = Some(Following {
            begun: false,
            lost: None,
        });
        self.show(start);
        self.jobs.push(Job::Follow { start, target });
    }

    /// The object was found where it was clicked. Points before this frame stay,
    /// and later ones make way.
    pub(crate) fn follow_begun(&mut self, frame: usize, mark: Mark) {
        let Some(following) = &mut self.following else {
            return;
        };
        following.begun = true;
        self.trouble = None;
        self.tool = None;
        self.step = Step::Graph;
        self.edit("tracking", |p| {
            let zero = zero_is_automatic(p);
            p.marks.split_off(&frame);
            p.marks.insert(frame, mark);
            if zero {
                zero_at_start(p);
            }
        });
        self.show(frame);
    }

    pub(crate) fn follow_step(&mut self, step: follow::Step) {
        let Some(following) = &mut self.following else {
            return;
        };
        match step.found {
            Ok(mark) => {
                following.lost = None;
                // One run is one step to undo. The graph is worked out later, once
                // for all the points that arrive together.
                self.history.extend(|p| {
                    p.marks.insert(step.frame, mark);
                });
                self.frame = step.frame;
            }
            Err(why) => {
                following.lost.get_or_insert(Trouble {
                    frame: step.frame,
                    why,
                });
            }
        }
    }

    /// Bring the graph up to date after points have arrived.
    pub(crate) fn caught_up(&mut self) {
        self.work();
    }

    pub(crate) fn follow_ended(&mut self) {
        let Some(following) = self.following.take() else {
            return;
        };
        if following.begun {
            self.trouble = following.lost;
        }
        if let Some(trouble) = self.trouble {
            self.show(trouble.frame);
        }
    }

    /// Stop a run, keeping the points so far.
    pub fn stop(&mut self) {
        if self.following.take().is_some() {
            self.jobs.push(Job::StopFollowing);
        }
    }

    /// The place where tracking stopped is where the motion ends.
    pub fn finish(&mut self) {
        self.trouble = None;
        self.tool = None;
        if let Some(last) = self.project().marks.keys().next_back().copied() {
            self.show(last);
        }
    }

    /// Put a point by hand and move on to the next frame, ready for another.
    fn place(&mut self, frame: usize, at: Point) {
        let (time, at) = (self.clip.time(frame), self.inside(at));
        self.edit("point put by hand", |p| {
            let zero = zero_is_automatic(p);
            let near = p.marks.range(..=frame).next_back();
            let near = near.or_else(|| p.marks.range(frame..).next());
            let radius = near.map_or(USUAL_RADIUS, |(_, m)| m.radius);
            p.marks.insert(frame, Mark::by_hand(time, at, radius));
            if zero {
                zero_at_start(p);
            }
        });
        self.tool = Some(Tool::Place);
        self.step = Step::Graph;
        self.show(frame + 1);
    }

    /// Take away the point in the frame asked for.
    pub fn remove_point(&mut self) {
        let frame = self.frame;
        if self.is_settled() && self.project().marks.contains_key(&frame) {
            self.edit("removing a point", |p| {
                p.marks.remove(&frame);
            });
            if self.project().marks.is_empty() {
                self.step = Step::Object;
            }
        }
    }
}

/// Zero is where the motion starts, unless the user has put it elsewhere.
fn zero_is_automatic(p: &Project) -> bool {
    let corner = Point::new(0.0, 2.0 * p.calibration.lens.centre.y);
    let start = p.marks.first_key_value().map(|(_, m)| m.pixel);
    p.calibration.origin == corner || Some(p.calibration.origin) == start
}

fn zero_at_start(p: &mut Project) {
    if let Some((_, first)) = p.marks.first_key_value() {
        p.calibration.origin = first.pixel;
    }
}
