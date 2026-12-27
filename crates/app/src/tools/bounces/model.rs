//! What is known of the bounces of the chosen object, and the words for it.

use crate::model::Session;
use crate::ui::unbroken;
use tracker_core::analysis::{AtBounce, NoSpeed, Proposal, Quantity};
use tracker_core::geom::Measured;
use tracker_core::kinematics::Vector;
use tracker_core::project::{Bounce, TrackedObject};

/// In one piece, so that no number is read without its uncertainty.
fn told(value: Measured, unit: &str) -> String {
    unbroken(&crate::model::told(value, unit))
}

pub const KEY: &str = "bounces";

/// Changes whenever the bounces can have.
pub type State = (u64, u32);

pub fn state(session: &Session) -> State {
    (session.revision(), session.chosen_object().number)
}

/// The marked bounces and those to propose. Working them out takes a while for a long clip.
#[derive(Clone, Debug, Default)]
pub struct Known {
    pub marked: Vec<AtBounce>,
    pub proposed: Vec<Proposal>,
}

impl Known {
    pub fn of(session: &Session) -> Self {
        let proposed = session.project().propose_bounces(session.object());
        Self {
            marked: session.analysis().bounces(),
            // Without a scale that makes sense there is no graph, and the tool says why.
            proposed: proposed.unwrap_or_default(),
        }
    }
}

/// What can be marked at the frame on show, clear of what is marked already.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Here {
    /// Between this frame and the next that has a point.
    pub between: Option<Bounce>,
    /// While this frame was taken.
    pub during: Option<Bounce>,
}

/// Goes by the points in use, so that a frame without one is never the edge of a bounce.
pub fn here(session: &Session) -> Here {
    let rows = &session.analysis().rows;
    let frame = session.frame();
    let next = rows.partition_point(|row| row.frame <= frame);
    let at = |k: Option<usize>| Some(rows.get(k?)?.frame);
    let (last, after) = (at(next.checked_sub(1)), at(Some(next)));
    let bounce = |before: Option<usize>, after: Option<usize>| {
        let (before, after) = before.zip(after)?;
        let bounce = Bounce { before, after };
        let marked = &session.object().bounces;
        let is_free = marked.iter().all(|other| bounce.is_clear_of(*other));
        is_free.then_some(bounce)
    };
    let has_point = last == Some(frame);
    Here {
        between: bounce(last, after),
        during: has_point
            .then(|| bounce(at(next.checked_sub(2)), after))
            .flatten(),
    }
}

/// Such as `frames 28 and 29`, or `frame 29` for a bounce that lasted while it was taken.
pub fn place(object: &TrackedObject, bounce: Bounce) -> String {
    let Bounce { before, after } = bounce;
    let inside: Vec<usize> = object
        .marks
        .range(bounce.between())
        .map(|(frame, _)| *frame)
        .collect();
    match inside[..] {
        [one] => format!("in frame {one}"),
        _ => format!("between frames {before} and {after}"),
    }
}

/// Lines on one marked bounce, the main ones first.
pub fn lines(session: &Session, bounce: &AtBounce) -> Vec<String> {
    let unit = Quantity::Speed.unit(&session.analysis().unit);
    let speed = |when: &str, side: usize, velocity: Result<Vector, NoSpeed>| {
        let known = velocity.map(|v| bounce.speeds[side].unwrap_or(v.magnitude()));
        let said = known.map_or_else(|why| why.to_string(), |speed| told(speed, &unit));
        format!("Speed just {when}: {said}")
    };
    let ratio = match bounce.ratio {
        Ok(ratio) => format!("Vertical speed after ÷ before = {}", told(ratio, "")),
        Err(why) => why.to_string(),
    };
    let mut lines = vec![
        speed("before", 0, bounce.before),
        speed("after", 1, bounce.after),
        ratio,
    ];
    let parts = |when: &str, v: Vector| {
        let (x, y) = (told(v.x, &unit), told(v.y, &unit));
        format!("Just {when}: vx = {x}, vy = {y}")
    };
    lines.extend(bounce.before.map(|v| parts("before", v)));
    lines.extend(bounce.after.map(|v| parts("after", v)));
    lines.extend(bounce.time.map(|time| format!("Time: {}", told(time, "s"))));
    lines
}

/// Such as `The velocity changes by 8.7 m/s ± 0.3 m/s.`
pub fn change(session: &Session, jump: Measured) -> String {
    let unit = Quantity::Speed.unit(&session.analysis().unit);
    format!("The velocity changes by {}.", told(jump, &unit))
}
