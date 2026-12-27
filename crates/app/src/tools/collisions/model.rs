//! What the collision tool saves: which two objects, their masses, and which frames.

use super::mass::SENSIBLE;
use crate::model::{Listed, Session, Unit};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tracker_core::geom::Measured;

pub const KEY: &str = "collisions";

/// No project shows more objects.
const MOST: usize = 50;

/// From one frame to another, with both of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frames {
    pub from: usize,
    pub to: usize,
}

/// The frames used on each side of the contact.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sides {
    pub before: Frames,
    pub after: Frames,
}

/// What somebody has chosen. All that is missing is found from the points.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// The lasting numbers of two objects.
    pub objects: Option<[u32; 2]>,
    /// Only ever saved together with the objects.
    pub sides: Option<Sides>,
    /// In kilograms, by the lasting number of the object.
    pub masses: BTreeMap<u32, Measured>,
}

/// One of the four ends of the frames used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    BeforeFrom,
    BeforeTo,
    AfterFrom,
    AfterTo,
}

impl Frames {
    pub fn contain(&self, frame: usize) -> bool {
        (self.from..=self.to).contains(&frame)
    }
}

impl Edge {
    pub const ALL: [Self; 4] = [
        Self::BeforeFrom,
        Self::BeforeTo,
        Self::AfterFrom,
        Self::AfterTo,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::BeforeFrom => "First frame before",
            Self::BeforeTo => "Last frame before",
            Self::AfterFrom => "First frame after",
            Self::AfterTo => "Last frame after",
        }
    }
}

impl Sides {
    /// The frames on each side of the one in which they touch, out of the frames in which
    /// both are seen. They may touch in its neighbours too, so those are left out.
    pub fn around(contact: usize, shared: &[usize]) -> Option<Self> {
        let (before, from) = shared.split_at(shared.partition_point(|frame| *frame < contact));
        let after = &from[from.partition_point(|frame| *frame == contact)..];
        let (before, after) = (before.split_last()?.1, after.split_first()?.1);
        let whole = |frames: &[usize]| {
            Some(Frames {
                from: *frames.first()?,
                to: *frames.last()?,
            })
        };
        Some(Self {
            before: whole(before)?,
            after: whole(after)?,
        })
    }

    pub fn at(&self, edge: Edge) -> usize {
        match edge {
            Edge::BeforeFrom => self.before.from,
            Edge::BeforeTo => self.before.to,
            Edge::AfterFrom => self.after.from,
            Edge::AfterTo => self.after.to,
        }
    }

    /// With one end in another frame, if they are still in order then.
    pub fn with(mut self, edge: Edge, frame: usize) -> Option<Self> {
        *match edge {
            Edge::BeforeFrom => &mut self.before.from,
            Edge::BeforeTo => &mut self.before.to,
            Edge::AfterFrom => &mut self.after.from,
            Edge::AfterTo => &mut self.after.to,
        } = frame;
        self.are_in_order().then_some(self)
    }

    /// With one end moved to the next frame in which both are seen.
    pub fn stepped(self, edge: Edge, later: bool, shared: &[usize]) -> Option<Self> {
        let now = self.at(edge);
        let next = if later {
            shared.iter().find(|frame| **frame > now)
        } else {
            shared.iter().rev().find(|frame| **frame < now)
        };
        self.with(edge, *next?)
    }

    /// One frame less on each side, next to the contact.
    pub fn further_apart(self, shared: &[usize]) -> Option<Self> {
        self.stepped(Edge::BeforeTo, false, shared)?
            .stepped(Edge::AfterFrom, true, shared)
    }

    /// Whether any of these frames lies between the ones that `clear` leaves on each side.
    pub fn reach_into(&self, clear: Self) -> [bool; 2] {
        [
            self.before.to > clear.before.to,
            self.after.from < clear.after.from,
        ]
    }

    fn are_in_order(&self) -> bool {
        self.before.from <= self.before.to
            && self.before.to < self.after.from
            && self.after.from <= self.after.to
    }
}

impl Choice {
    /// What the project says. It comes from a file, so it may make no sense.
    pub fn of(session: &Session) -> Result<Self, String> {
        let choice: Self = session.part(KEY)?;
        let makes_sense = choice.objects.is_none_or(|[one, other]| one != other)
            && choice.sides.is_none_or(|sides| {
                choice.objects.is_some()
                    && sides.are_in_order()
                    && sides.after.to <= session.clip.last()
            })
            && choice.masses.len() <= MOST
            && choice.masses.values().all(|mass| {
                SENSIBLE.contains(&mass.value) && (0.0..mass.value).contains(&mass.sigma)
            });
        if makes_sense {
            Ok(choice)
        } else {
            Err(
                "What this project says about a collision makes no sense, so it is not shown."
                    .into(),
            )
        }
    }

    pub fn save(self, session: &mut Session, label: &'static str) -> Result<(), String> {
        session.set_part(KEY, label, &self)
    }

    /// The two objects, and the frames chosen for them. If one is gone, it is about the
    /// first two that have points.
    pub fn pair<'a>(&self, session: &'a Session) -> Option<([&'a Listed; 2], Option<Sides>)> {
        let mut with_points = session.objects().iter().filter(|object| object.has_marks);
        let find = |number: u32| with_points.clone().find(|object| object.number == number);
        let chosen = self
            .objects
            .and_then(|[one, other]| Some([find(one)?, find(other)?]));
        match chosen {
            Some(pair) => Some((pair, self.sides)),
            None => Some(([with_points.next()?, with_points.next()?], None)),
        }
    }
}

/// The mass of an object in kilograms, if anybody has typed it, here or for the command
/// line.
pub fn mass(session: &Session, object: &Listed) -> Option<Measured> {
    let choice = Choice::of(session).unwrap_or_default();
    let typed = choice.masses.get(&object.number).copied();
    typed.or(session.project().objects[object.place].mass)
}

/// All that is typed until [`Session::settle`] is one step to undo.
pub fn set_mass(session: &mut Session, object: &Listed, to: Measured) -> Result<(), String> {
    if mass(session, object) == Some(to) {
        return Ok(());
    }
    let mut choice = Choice::of(session)?;
    choice.masses.insert(object.number, to);
    let listed = |number: &u32| session.objects().iter().any(|o| o.number == *number);
    choice.masses.retain(|number, _| listed(number));
    session.adjust_part(KEY, "mass of an object", &choice)
}

/// Why no collision can be worked out, and what to do about it.
pub fn why_not(session: &Session) -> Option<String> {
    let choice = match Choice::of(session) {
        Ok(choice) => choice,
        Err(why) => return Some(why),
    };
    if choice.pair(session).is_none() {
        let what = "This needs two objects with points. Add another object beside the graph \
                    first.";
        return Some(what.into());
    }
    let calibration = &session.project().calibration;
    if calibration.scale.is_none() {
        return Some("This needs a known length. Set one first.".into());
    }
    if session.unit().is_none() {
        let what = "Lengths in this project are not in m, cm or mm. Set the known \
                    length again in one of those first.";
        return Some(what.into());
    }
    if calibration.scale_uncertainty().is_none() {
        let what = "This does not work yet with marks along a ruler or a camera correction. \
                    Set a known length with two ends, or remove the lens correction.";
        return Some(what.into());
    }
    None
}

/// What to multiply a length by to have it in metres.
pub fn metres(session: &Session) -> Option<f64> {
    session.unit()?.turn(1.0, Unit::Metres)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDES: Sides = Sides {
        before: Frames { from: 0, to: 8 },
        after: Frames { from: 12, to: 20 },
    };

    #[test]
    fn a_contact_leaves_its_own_frame_and_the_next_ones_out() {
        let shared: Vec<usize> = (0..=20).step_by(2).collect();
        let sides = Sides::around(10, &shared).unwrap();
        assert_eq!((sides.before.to, sides.after.from), (6, 14));
        // Nobody marked frame 11.
        let sides = Sides::around(11, &shared).unwrap();
        assert_eq!((sides.before.to, sides.after.from), (8, 14));
        assert_eq!(Sides::around(0, &shared), None);
        assert_eq!(Sides::around(2, &shared), None);
        assert_eq!(Sides::around(18, &shared), None);
        assert_eq!(Sides::around(20, &shared), None);
        assert_eq!(Sides::around(3, &[]), None);
    }

    #[test]
    fn frames_beside_the_contact_are_noticed_on_either_side() {
        let with = |edge, frame| SIDES.with(edge, frame).unwrap().reach_into(SIDES);
        assert_eq!(SIDES.reach_into(SIDES), [false, false]);
        assert_eq!(with(Edge::BeforeTo, 9), [true, false]);
        assert_eq!(with(Edge::AfterFrom, 11), [false, true]);
        assert_eq!(with(Edge::BeforeTo, 7), [false, false]);
        assert_eq!(with(Edge::AfterFrom, 13), [false, false]);
    }

    #[test]
    fn ends_move_over_the_frames_with_points_and_stay_in_order() {
        let shared: Vec<usize> = (0..=20).step_by(2).collect();
        let apart = SIDES.further_apart(&shared).unwrap();
        assert_eq!((apart.before.to, apart.after.from), (6, 14));
        let nearer = SIDES.stepped(Edge::BeforeTo, true, &shared).unwrap();
        assert_eq!(nearer.before.to, 10);
        // They would be the same frame.
        assert_eq!(nearer.stepped(Edge::BeforeTo, true, &shared), None);
        assert_eq!(SIDES.stepped(Edge::BeforeFrom, false, &shared), None);
        assert_eq!(SIDES.stepped(Edge::AfterTo, true, &shared), None);
        assert_eq!(SIDES.with(Edge::AfterTo, 11), None);
        for edge in Edge::ALL {
            let same = SIDES.with(edge, SIDES.at(edge));
            assert_eq!(same, Some(SIDES), "{}", edge.name());
        }
    }
}
