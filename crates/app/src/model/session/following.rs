//! Following the object from one click.

use super::{Aim, Session, Step, Tool};
use crate::model::Job;
use tracker_core::follow::{self, Target};
use tracker_core::geom::Point;
use tracker_core::track::Miss;

/// A run under way.
#[derive(Clone, Copy, Debug)]
pub(super) struct Following {
    /// Whether the object has been found where it was clicked.
    begun: bool,
    /// How many points there are if nothing more is found than the click.
    points: usize,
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

    /// Which places before the one where tracking stopped may be wrong, if any. The why
    /// is told beside the numbers, as there is no room for it where this is shown.
    pub fn check_before(&self) -> Option<String> {
        let lost = self.trouble?.frame;
        let ask = self.project().check_before(self.object, lost)?;
        ask.words.split_inclusive('.').next().map(str::to_owned)
    }

    /// Whether tracking stopped short and the user has not said yet how to go on.
    pub fn has_stopped(&self) -> bool {
        self.trouble.is_some() && self.tool.is_none() && self.step == Step::Graph
    }

    /// Whether another click is needed and the last one led no further. Marking by hand
    /// then gets on faster.
    pub fn is_stuck(&self) -> bool {
        self.found_nothing && self.aim() == Aim::Object(Tool::Follow)
    }

    /// Whether a run has been asked for and nothing has come of it yet.
    pub(super) fn is_starting(&self) -> bool {
        self.following.is_some_and(|following| !following.begun)
    }

    pub(super) fn follow_click(&mut self, frame: usize, at: Point) {
        self.follow(frame, Target { at, radius: None });
    }

    pub(super) fn follow(&mut self, start: usize, target: Target) {
        self.pause();
        self.found_nothing = false;
        let marks = &self.object().marks;
        let points = marks.len() + usize::from(!marks.contains_key(&start));
        self.following = Some(Following {
            begun: false,
            points,
            lost: None,
        });
        self.show(start);
        let run = self.object().next_run();
        self.jobs.push(Job::Follow { start, target, run });
    }

    /// Keep what was found in one frame. The first is the click itself: points
    /// before it stay, and old tracking after it makes way.
    pub fn follow_step(&mut self, step: &follow::Step) {
        let Some(following) = &mut self.following else {
            return;
        };
        let begins = !following.begun;
        following.begun = true;
        match step.found {
            Ok(_) => following.lost = None,
            Err(why) => {
                following.lost.get_or_insert(Trouble {
                    frame: step.frame,
                    why,
                });
            }
        }
        let object = self.object;
        if begins {
            self.trouble = None;
            if self.tool == Some(Tool::Follow) {
                self.put_down();
            }
            self.step = Step::Graph;
            self.edit("tracking", |p| {
                p.record(object, step);
            });
        } else {
            // One run is one step to undo. The graph is worked out later, once for
            // all the points that arrive together.
            self.history.extend(|p| p.record(object, step));
        }
        if step.found.is_ok() {
            self.show(step.frame);
        }
    }

    /// Bring the graph up to date after points have arrived.
    pub fn caught_up(&mut self) {
        self.work();
    }

    /// Nothing more will come from this run.
    pub fn follow_ended(&mut self) {
        let Some(following) = self.following else {
            return;
        };
        self.leave_run();
        if following.begun {
            let is_more = self.object().marks.len() > following.points;
            self.found_nothing = self.trouble.is_some() && !is_more;
            self.show_trouble();
        } else {
            // The object is in the frame that was clicked, so stay there.
            self.found_nothing = true;
        }
    }

    fn show_trouble(&mut self) {
        if let Some(trouble) = self.trouble {
            self.show(trouble.frame);
            self.show_used();
        }
    }

    /// Forget the run, but not where it lost the object.
    fn leave_run(&mut self) {
        let following = self.following.take();
        if let Some(following) = following.filter(|following| following.begun) {
            self.trouble = following.lost;
        }
    }

    /// Stop a run, keeping the points so far.
    pub fn stop(&mut self) {
        if self.is_following() {
            self.halt();
            self.show_trouble();
        }
    }

    /// Stop a run without going to another frame.
    pub(super) fn halt(&mut self) {
        if self.is_following() {
            self.leave_run();
            self.jobs.push(Job::StopFollowing);
        }
    }

    /// Nothing more to mark: the motion ends with the last point.
    pub fn finish(&mut self) {
        self.trouble = None;
        self.put_down();
        if let Some(last) = self.object().marks.keys().next_back().copied() {
            self.show(last);
        }
    }

    /// From the frame shown on, tracking followed the wrong thing. Take those points
    /// away and be ready for a click here. Points put by hand stay.
    pub fn went_wrong_here(&mut self) {
        if !self.is_settled() {
            return;
        }
        let (object, from) = (self.object, self.frame);
        self.edit("removing wrong points", |p| {
            let object = &mut p.objects[object];
            object.marks.retain(|f, m| *f < from || m.run.is_none());
            object.missed.retain(|f| *f < from);
        });
        self.trouble = None;
        self.found_nothing = false;
        self.use_tool(Some(self.way_to_mark));
        if !self.is_done(Step::Object) {
            self.step = Step::Object;
        }
    }
}
