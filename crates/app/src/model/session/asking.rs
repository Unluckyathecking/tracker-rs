//! What tracking has to ask the user: which outline was meant, how large the object is
//! if none fits, and whether the size that the program chose is right.

use super::{Aim, Session, Step};
use std::collections::BTreeSet;
use tracker_core::follow::Target;
use tracker_core::geom::Point;
use tracker_core::project::Mark;
use tracker_core::track::Object;

/// A click this share of the radius outside an outline still means it.
const NEAR: f64 = 0.35;

/// Sizes that differ by no more than this share are the same to the user.
const SAME_SIZE: f64 = 0.15;

#[derive(Clone, Debug, Default)]
pub(super) struct Asking {
    choice: Option<Choice>,
    /// Whether the user is to draw a circle round the object.
    draws: bool,
    /// Its middle and radius so far.
    circle: Option<(Point, f64)>,
    /// Runs whose size the program chose and nobody has looked at.
    judged: BTreeSet<u32>,
    /// Sizes that the user has agreed to or given.
    agreed: Vec<f64>,
}

/// A click that could mean any of several things.
#[derive(Clone, Debug)]
struct Choice {
    frame: usize,
    outlines: Vec<Object>,
}

impl Session {
    /// What a click means while an answer is needed before tracking can begin.
    pub(super) fn asked_aim(&self) -> Option<Aim> {
        if self.asking.draws {
            return Some(Aim::Circle);
        }
        self.outlines().map(|_| Aim::Outline)
    }

    /// The outlines to choose from in the frame asked for.
    pub fn outlines(&self) -> Option<&[Object]> {
        let choice = self.asking.choice.as_ref()?;
        (choice.frame == self.frame).then_some(&choice.outlines)
    }

    /// The outline that a click here would choose: the smallest around it, or else the
    /// nearest if that is close.
    pub fn outline_at(&self, at: Point) -> Option<Object> {
        let outside = |o: &Object| at.distance(o.centre) - o.radius;
        let all = self.outlines()?.iter();
        let around = all.clone().filter(|o| outside(o) <= 0.0);
        let near = all.filter(|o| outside(o) <= NEAR * o.radius);
        around
            .min_by(|a, b| a.radius.total_cmp(&b.radius))
            .or_else(|| near.min_by(|a, b| outside(a).total_cmp(&outside(b))))
            .copied()
    }

    /// The click could mean any of these, so nothing has been tracked.
    pub fn unclear(&mut self, outlines: Vec<Object>) {
        let Some(following) = self.following.take() else {
            return;
        };
        self.show(following.start);
        self.asking.choice = Some(Choice {
            frame: following.start,
            outlines,
        });
    }

    pub(super) fn choose_click(&mut self, frame: usize, at: Point) {
        if frame != self.frame {
            return;
        }
        if let Some(Object { centre, radius, .. }) = self.outline_at(at) {
            let target = Target {
                at: centre,
                radius: Some(radius),
            };
            self.follow(frame, target);
        } else {
            // Something else was meant.
            self.stop_asking();
            self.follow_click(frame, at);
        }
    }

    /// None of the outlines fits, so the user draws one.
    pub fn draw_outline(&mut self) {
        self.pause();
        self.put_away();
        self.put_down();
        self.stop_asking();
        self.asking.draws = true;
    }

    pub fn circle(&self) -> Option<(Point, f64)> {
        self.asking.circle
    }

    /// From the middle of the object to its edge.
    pub fn draw_circle(&mut self, middle: Point, edge: Point) {
        let middle = self.inside(middle);
        self.asking.circle = Some((middle, middle.distance(edge)));
    }

    /// Track what the circle drawn on this frame holds.
    pub fn finish_circle(&mut self, frame: usize) {
        if let Some((at, radius)) = self.asking.circle.take() {
            let radius = Some(radius);
            self.follow(frame, Target { at, radius });
        }
    }

    /// Something else is being done now.
    pub(super) fn stop_asking(&mut self) {
        self.asking.choice = None;
        self.asking.draws = false;
        self.asking.circle = None;
    }

    /// A run has begun with this mark, and the program chose its size if `is_judged`.
    pub(super) fn has_begun(&mut self, mark: Mark, is_judged: bool) {
        self.stop_asking();
        let same = |size: &f64| (mark.radius / size - 1.0).abs() <= SAME_SIZE;
        if !is_judged {
            self.asking.agreed.push(mark.radius);
        } else if !self.asking.agreed.iter().any(same) {
            self.asking.judged.extend(mark.run);
        }
    }

    /// The first run whose size nobody has looked at: the frame that was clicked, the
    /// mark there, and the number of the run.
    fn unseen_size(&self) -> Option<(usize, Mark, u32)> {
        let is_open = |run: &u32| self.asking.judged.contains(run);
        self.object().marks.iter().find_map(|(frame, mark)| {
            let run = mark.run.filter(is_open).filter(|_| mark.is_click())?;
            Some((*frame, *mark, run))
        })
    }

    /// Whether to ask if the circle holds the whole object.
    pub fn asks_size(&self) -> bool {
        self.unseen_size().is_some() && self.asked_aim().is_none()
    }

    /// Whether that circle is in the frame asked for.
    pub fn shows_size(&self) -> bool {
        let here = self.object().marks.get(&self.frame);
        let run = self.unseen_size().map(|(_, _, run)| run);
        run.is_some() && here.and_then(|mark| mark.run) == run
    }

    /// Go to where the circle was found.
    pub fn show_size(&mut self) {
        if let Some((frame, ..)) = self.unseen_size() {
            self.pause();
            self.show(frame);
        }
    }

    pub fn agree_to_size(&mut self) {
        if let Some((_, mark, run)) = self.unseen_size() {
            self.asking.judged.remove(&run);
            self.asking.agreed.push(mark.radius);
        }
    }

    /// The circle does not hold the whole object. Take back all that was tracked with
    /// it in one step, and let the user draw it. All other points stay. Undoing this
    /// asks again.
    pub fn refuse_size(&mut self) {
        let Some((from, _, run)) = self.unseen_size() else {
            return;
        };
        self.halt();
        let object = self.object;
        self.edit("removing wrong points", |p| {
            let object = &mut p.objects[object];
            let is_next = |m: &Mark| m.is_click() && m.run.is_some() && m.run != Some(run);
            let mut after = object.marks.range(from..);
            let end = after
                .find(|(_, m)| is_next(m))
                .map_or(usize::MAX, |(f, _)| *f);
            object.marks.retain(|_, m| m.run != Some(run));
            object.missed.retain(|f| !(from..end).contains(f));
            object.to_check.retain(|f| !(from..end).contains(f));
        });
        self.trouble = None;
        self.found_nothing = false;
        if !self.is_done(Step::Object) {
            self.step = Step::Object;
        }
        self.draw_outline();
        self.show(from);
    }
}
