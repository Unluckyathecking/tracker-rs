//! What the centre of mass tool saves: which objects, and the mass of each.

use super::mass::SENSIBLE;
use crate::model::{Listed, Session};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use tracker_core::geom::Measured;

pub const KEY: &str = "centre_of_mass";

/// No project shows more objects.
const MOST: usize = 50;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// The lasting numbers of the objects. Nothing until somebody has typed a mass here or
    /// chosen, and then no object that is added later comes in by itself.
    pub objects: Option<BTreeSet<u32>>,
    /// In kilograms, by the lasting number of the object.
    pub masses: BTreeMap<u32, Measured>,
}

fn is_sensible(mass: &Measured) -> bool {
    SENSIBLE.contains(&mass.value) && (0.0..mass.value).contains(&mass.sigma)
}

impl Choice {
    /// What the project says. It comes from a file, so it may make no sense.
    pub fn of(session: &Session) -> Result<Self, String> {
        let choice: Self = session.part(KEY)?;
        let makes_sense = choice.objects.as_ref().is_none_or(|o| o.len() <= MOST)
            && choice.masses.len() <= MOST
            && choice.masses.values().all(is_sensible);
        if makes_sense {
            Ok(choice)
        } else {
            Err(
                "What this project says about a centre of mass makes no sense, so it is not \
                 shown."
                    .into(),
            )
        }
    }

    /// The lasting numbers of the objects it is about. All that have points until somebody
    /// chooses.
    pub fn numbers(&self, session: &Session) -> BTreeSet<u32> {
        let with_points = session.objects().iter().filter(|object| object.has_marks);
        let all = || with_points.map(|object| object.number).collect();
        self.objects.clone().unwrap_or_else(all)
    }

    /// The mass of an object, typed here or for the command line.
    pub fn mass(&self, session: &Session, object: &Listed) -> Option<Measured> {
        let typed = self.masses.get(&object.number).copied();
        let other = || session.project().objects[object.place].mass;
        typed.or_else(|| other().filter(is_sensible))
    }
}

/// Take an object in or leave it out. One that has been removed is forgotten with it.
pub fn include(session: &mut Session, number: u32, is_in: bool) -> Result<(), String> {
    change(session, |numbers| {
        if is_in {
            numbers.insert(number);
        } else {
            numbers.remove(&number);
        }
    })
}

/// Keep to the objects that are chosen now and still there.
pub fn keep(session: &mut Session) -> Result<(), String> {
    change(session, |_| {})
}

/// Take the centre of mass away, with all that was typed for it here.
pub fn remove(session: &mut Session) -> Result<(), String> {
    session.set_part(KEY, "removing the centre of mass", &Choice::default())
}

fn change(session: &mut Session, change: impl FnOnce(&mut BTreeSet<u32>)) -> Result<(), String> {
    let mut choice = Choice::of(session)?;
    let mut numbers = choice.numbers(session);
    change(&mut numbers);
    numbers.retain(|number| is_listed(session, *number));
    choice.objects = Some(numbers);
    session.set_part(KEY, "objects of a centre of mass", &choice)
}

/// All that is typed until [`Session::settle`] is one step to undo.
pub fn set_mass(session: &mut Session, object: &Listed, to: Measured) -> Result<(), String> {
    let mut choice = Choice::of(session)?;
    if choice.mass(session, object) == Some(to) {
        return Ok(());
    }
    choice.objects = Some(choice.numbers(session));
    choice.masses.insert(object.number, to);
    choice
        .masses
        .retain(|number, _| is_listed(session, *number));
    session.adjust_part(KEY, "mass of an object", &choice)
}

pub fn is_listed(session: &Session, number: u32) -> bool {
    session.objects().iter().any(|o| o.number == number)
}

/// Why there can be no centre of mass, and what to do about it.
pub fn why_not(session: &Session) -> Option<String> {
    if let Err(why) = Choice::of(session) {
        return Some(why);
    }
    let with_points = session.objects().iter().filter(|object| object.has_marks);
    (with_points.count() < 2).then(|| {
        "This needs two objects with points. Add another object beside the graph first.".into()
    })
}
