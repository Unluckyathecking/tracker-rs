//! Marking where the chosen object bounced or was knocked.

use super::Session;
use tracker_core::project::{Bounce, MOST_BOUNCES};

const WAIT: &str = "Wait until tracking has finished, or stop it first.";
const TAKEN: &str = "A bounce is marked here already. Remove that one first.";

impl Session {
    /// Mark a bounce of the chosen object, as one step to undo. `instead_of` is a mark that it
    /// takes the place of.
    pub fn mark_bounce(
        &mut self,
        bounce: Bounce,
        instead_of: Option<Bounce>,
    ) -> Result<(), String> {
        let old = &self.object().bounces;
        let mut new: Vec<Bounce> = old.clone();
        new.retain(|other| Some(*other) != instead_of);
        if !new.iter().all(|other| bounce.is_clear_of(*other)) {
            return Err(TAKEN.into());
        }
        if new.len() >= MOST_BOUNCES {
            return Err(format!(
                "An object can have at most {MOST_BOUNCES} marked bounces."
            ));
        }
        new.push(bounce);
        new.sort_unstable();
        self.set_bounces("marking a bounce", new)
    }

    pub fn remove_bounce(&mut self, bounce: Bounce) -> Result<(), String> {
        let mut new = self.object().bounces.clone();
        new.retain(|other| *other != bounce);
        self.set_bounces("removing a bounce", new)
    }

    fn set_bounces(&mut self, label: &'static str, bounces: Vec<Bounce>) -> Result<(), String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        let object = self.object;
        self.settle();
        self.edit(label, |project| project.objects[object].bounces = bounces);
        self.settle();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{FRAMES, opened, tracked};
    use tracker_core::project::TrackedObject;

    fn session() -> Session {
        let mut opened = opened();
        for name in ["Ball", "Cart"] {
            opened.project.objects.push(TrackedObject {
                marks: (0..FRAMES).map(|n| (n, tracked(n, 0, 0))).collect(),
                ..TrackedObject::new(name)
            });
        }
        Session::new(opened)
    }

    #[test]
    fn each_mark_is_one_step_and_belongs_to_the_chosen_object() {
        let mut session = session();
        let before = session.project().clone();
        session.mark_bounce(Bounce::after(30), None).unwrap();
        session.mark_bounce(Bounce::after(20), None).unwrap();
        let both = vec![Bounce::after(20), Bounce::after(30)];
        assert_eq!(session.object().bounces, both);
        assert_eq!(session.project().objects[1], before.objects[1]);
        assert!(session.analysis().rows[31].part > session.analysis().rows[30].part);
        assert_eq!(session.can_undo(), Some("marking a bounce"));
        session.undo();
        assert_eq!(session.object().bounces, both[1..]);
        session.redo();
        session.remove_bounce(both[1]).unwrap();
        assert_eq!(session.object().bounces, both[..1]);
        for _ in 0..3 {
            session.undo();
        }
        assert_eq!(session.project(), &before);
    }

    #[test]
    fn marks_cannot_overlap_but_one_can_take_the_place_of_another() {
        let mut session = session();
        session.mark_bounce(Bounce::after(30), None).unwrap();
        let near = Bounce::during(31).unwrap();
        assert_eq!(session.mark_bounce(near, None), Err(TAKEN.into()));
        session.mark_bounce(near, Some(Bounce::after(30))).unwrap();
        assert_eq!(session.object().bounces, [near]);
        session.undo();
        assert_eq!(session.object().bounces, [Bounce::after(30)]);
    }

    #[test]
    fn there_is_a_most() {
        let mut opened = opened();
        opened.project.clip.frames = 1000;
        opened.clip.times = (0..1000).map(|n| n as f64 / 60.0).collect();
        opened.project.objects.push(TrackedObject {
            bounces: (0..MOST_BOUNCES).map(Bounce::after).collect(),
            ..TrackedObject::new("Ball")
        });
        let mut session = Session::new(opened);
        assert!(session.mark_bounce(Bounce::after(900), None).is_err());
        assert_eq!(session.object().bounces.len(), MOST_BOUNCES);
    }
}
