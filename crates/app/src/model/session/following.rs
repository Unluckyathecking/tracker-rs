//! Following the object from one circle.

use super::change::TAKE_BACK;
use super::zero::Basis;
use super::{Aim, Session, Step, Tool, limits};
use crate::model::Job;
use tracker_core::follow::{self, Circle};
use tracker_core::project::{ClipRange, Mark, TrackedObject};
use tracker_core::track::Miss;

/// A run under way.
#[derive(Clone, Debug)]
pub(super) struct Following {
    start: usize,
    /// Whether the user drew the circle.
    is_drawn: bool,
    /// The object before the click, and where tracking had stopped then.
    before: (TrackedObject, Option<Trouble>),
    /// The part used before the click, which can begin elsewhere after it.
    range: Option<ClipRange>,
    /// What was measured from somewhere else before the click, if that was being told.
    basis: Option<Basis>,
    /// Whether the object has been found where it was clicked.
    begun: bool,
    /// Whether it has been found in any frame after that.
    found: bool,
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
        // Nobody needs the object where the clip is not used.
        self.trouble
            .filter(|trouble| self.is_in_part(trouble.frame))
    }

    /// What helps against a blur, if the object moved fast just before tracking stopped, or
    /// was lost straight after the click.
    pub fn if_blurred(&self) -> Option<&'static str> {
        if let Some(why) = self.why_lost_at_once() {
            return follow::if_blurred_at_once(why);
        }
        let Trouble { frame, why } = self.trouble?;
        self.project().if_blurred(self.object, frame, why)
    }

    /// Whether tracking stopped short and the user has not said yet how to go on.
    pub fn has_stopped(&self) -> bool {
        let is_free = self.tool.is_none() && self.asked_aim().is_none();
        self.trouble().is_some() && is_free && self.step == Step::Graph
    }

    /// Whether another click is needed and the last one led no further. Marking by hand
    /// then gets on faster.
    pub fn is_stuck(&self) -> bool {
        let is_needed = matches!(self.aim(), Aim::Object(Tool::Follow) | Aim::Circle);
        self.found_nothing && is_needed
    }

    /// Whether a run has been asked for and nothing has come of it yet.
    pub(super) fn is_starting(&self) -> bool {
        self.following.as_ref().is_some_and(|run| !run.begun)
    }

    pub(super) fn follow(&mut self, start: usize, circle: Circle) {
        self.pause();
        self.stop_asking();
        self.found_nothing = false;
        let marks = &self.object().marks;
        let points = marks.len() + usize::from(!marks.contains_key(&start));
        self.following = Some(Following {
            start,
            is_drawn: matches!(circle, Circle::Drawn { .. }),
            before: (self.object().clone(), self.trouble),
            range: self.project().range,
            basis: self.worked.before.clone(),
            begun: false,
            found: false,
            points,
            lost: None,
        });
        self.show(start);
        let run = self.object().next_run();
        self.jobs.push(Job::Follow {
            start,
            end: self.used_part().1,
            circle,
            run,
        });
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
            Ok(_) => {
                following.lost = None;
                following.found |= !begins;
            }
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
            let part = self.part_to_begin_at(step.frame);
            self.edit("tracking", |p| {
                p.range = part.or(p.range);
                p.record(object, step);
            });
        } else {
            // One run is one step to undo. The graph is worked out later, once for
            // all the points that arrive together.
            self.history
                .extend(limits::keeping_up(|p| p.record(object, step)));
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
        let Some(following) = &self.following else {
            return;
        };
        let Following {
            start,
            begun,
            points,
            is_drawn,
            ..
        } = *following;
        if self.leave_run() {
            return;
        }
        if begun {
            let is_more = self.object().marks.len() > points;
            self.found_nothing = self.trouble.is_some() && !is_more;
            self.show_trouble();
        } else {
            // The object is in the frame that was clicked, so stay there.
            self.found_nothing = true;
            if is_drawn {
                self.ask_to_draw(start);
            }
        }
    }

    fn show_trouble(&mut self) {
        if let Some(trouble) = self.trouble {
            self.show(trouble.frame);
            self.show_used();
        }
    }

    /// Forget the run, but not where it lost the object. If that was at once, ask for a
    /// better circle. Gives whether it was.
    fn leave_run(&mut self) -> bool {
        let Some(following) = self.following.take().filter(|run| run.begun) else {
            return false;
        };
        self.trouble = following.lost;
        let clicked = self.take_back(&following);
        let (Some(clicked), Some(lost)) = (clicked, following.lost) else {
            return false;
        };
        self.trouble = following.before.1;
        self.put_down();
        self.found_nothing = following.is_drawn;
        if !self.is_done(Step::Object) {
            self.step = Step::Object;
        }
        self.ask_again(following.start, clicked, lost.why);
        true
    }

    /// If nothing was found after the click, nothing shows that the right thing was found
    /// there. Then all is again as it was before, except that undo brings the click back.
    fn take_back(&mut self, following: &Following) -> Option<Mark> {
        if following.found || following.lost.is_none() {
            return None;
        }
        let (object, before) = (self.object, &following.before.0);
        let mut clicked = None;
        self.edit(TAKE_BACK, |p| {
            clicked = p.take_back_click(object, following.start);
            if clicked.is_some() {
                p.range = following.range;
                let object = &mut p.objects[object];
                // What the user can set during a run stays.
                *object = TrackedObject {
                    name: object.name.clone(),
                    mass: object.mass,
                    fit: object.fit,
                    ..before.clone()
                };
            }
        });
        if clicked.is_some() {
            self.worked.before.clone_from(&following.basis);
        }
        clicked
    }

    /// Stop a run, keeping the points so far.
    pub fn stop(&mut self) {
        if self.is_following() && !self.halt() {
            self.show_trouble();
        }
    }

    /// Stop a run without going to where it lost the object. Gives whether that was at
    /// once.
    pub(super) fn halt(&mut self) -> bool {
        if !self.is_following() {
            return false;
        }
        self.jobs.push(Job::StopFollowing);
        self.leave_run()
    }

    /// Stop a run that is about to be undone.
    pub(super) fn drop_run(&mut self) {
        if self.following.take().is_some() {
            self.jobs.push(Job::StopFollowing);
        }
    }

    /// Nothing more to mark: the motion ends with the last point.
    pub fn finish(&mut self) {
        self.trouble = None;
        self.put_down();
        let end = self.used_part().1;
        if let Some((&last, _)) = self.object().marks.range(..=end).next_back() {
            self.show(last);
        }
    }

    /// From the frame shown on, tracking followed the wrong thing. Take those points
    /// away and be ready for a click here. Points put by hand stay, and so do those
    /// after the part used.
    pub fn went_wrong_here(&mut self) {
        if !self.is_settled() {
            return;
        }
        if !self.is_in_part(self.frame) {
            self.show_used();
            return;
        }
        let (object, wrong) = (self.object, self.frame..=self.used_part().1);
        self.edit("removing wrong points", |p| {
            let object = &mut p.objects[object];
            let stays = |f: &usize| !wrong.contains(f);
            object.marks.retain(|f, m| stays(f) || m.run.is_none());
            object.missed.retain(stays);
        });
        self.click_again(self.way_to_mark);
    }

    /// Be ready for a click where points have just been taken away.
    pub(super) fn click_again(&mut self, tool: Tool) {
        self.trouble = None;
        self.found_nothing = false;
        self.use_tool(Some(tool));
        if !self.is_done(Step::Object) {
            self.step = Step::Object;
        }
    }
}
