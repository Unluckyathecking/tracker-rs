//! What the guide saves for a collision, and which steps are done.

use super::super::model::{Guide, HALF, SENSIBLE};
use crate::model::{Listed, Session, Step};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tracker_core::analysis::Analysis;
use tracker_core::geom::Measured;
use tracker_core::practicals::momentum::{
    EACH_SIDE, KEY, Meeting, Moment, NO_SCALE, Object, look, shared_frames,
};

/// Far more objects than anybody weighs.
const MOST: usize = 50;

/// A mass in kilograms, with what stands after its ±, or 0 if nothing does.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weighed {
    pub value: f64,
    pub half: f64,
}

/// What belongs to the collision in the clip that is open.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Own {
    /// By the lasting number of the object.
    pub masses: BTreeMap<u32, Weighed>,
    /// A frame in which they touch, if somebody has said so.
    pub touch: Option<usize>,
    /// How many more frames to leave out on each side of it.
    pub apart: usize,
}

impl Weighed {
    fn is_sound(self) -> bool {
        SENSIBLE.contains(&self.value) && (0.0..self.value).contains(&self.half)
    }

    fn measured(self) -> Measured {
        Measured::new(self.value, self.half / HALF)
    }
}

impl Own {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// `last` is the last frame of the clip.
    pub fn is_sound(&self, last: usize) -> bool {
        self.masses.len() <= MOST
            && self.masses.values().all(|mass| mass.is_sound())
            && self.touch.is_none_or(|touch| touch <= last)
            && self.apart <= last
    }

    /// Change it as one step to undo.
    pub fn change(
        session: &mut Session,
        label: &'static str,
        change: impl FnOnce(&mut Self),
    ) -> Result<(), String> {
        let mut guide = Guide::of(session)?;
        let before = guide.momentum.clone();
        change(&mut guide.momentum);
        if guide.momentum == before {
            return Ok(());
        }
        let listed = |number: &u32| session.objects().iter().any(|o| o.number == *number);
        guide.momentum.masses.retain(|number, _| listed(number));
        session.set_part(super::super::model::KEY, label, &guide)
    }
}

pub fn is_chosen(session: &Session) -> bool {
    Guide::of(session).is_ok_and(|guide| guide.chosen.as_deref() == Some(KEY))
}

/// The mass of an object, as typed here or saved with the object.
pub fn mass(session: &Session, own: &Own, object: &Listed) -> Option<Weighed> {
    let typed = own.masses.get(&object.number).copied();
    let saved = || {
        let mass = session.project().objects[object.place].mass?;
        let mass = Weighed {
            value: mass.value,
            half: mass.sigma * HALF,
        };
        Some(mass).filter(|mass| mass.is_sound())
    };
    typed.or_else(saved)
}

/// One thing to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Film,
    Length,
    One,
    Other,
    Masses,
    Moment,
}

/// How far the practical is. Everything is read from the project, so a step is done wherever
/// it was done, and undone with Undo.
pub struct Now {
    pub own: Own,
    /// The first two objects with points, and how many frames of each have one.
    pub pair: Vec<(Listed, usize)>,
    /// Whether there are more than two.
    pub is_crowded: bool,
    pub steps: Vec<(Stage, bool)>,
    /// Why the known length there is will not do.
    pub length_problem: Option<&'static str>,
    /// Frames with a point of both.
    pub shared: usize,
    /// All that comes of it, once there are two objects and a known length.
    pub meeting: Option<Result<Meeting, String>>,
}

impl Now {
    pub fn of(session: &Session) -> Self {
        let own = Guide::of(session).unwrap_or_default().momentum;
        let mut marked = session.objects().iter().filter(|object| object.has_marks);
        let objects: Vec<&Listed> = marked.by_ref().take(2).collect();
        let is_crowded = marked.next().is_some();
        let analyses: Vec<&Analysis> = objects
            .iter()
            .filter_map(|object| analysis(session, object))
            .collect();
        let masses = objects.iter().map(|object| mass(session, &own, object));
        let masses: Vec<Option<Weighed>> = masses.collect();

        let has_line = session.is_done(Step::Length);
        let length_problem = if !has_line {
            None
        } else if session.unit().is_none() {
            Some("This length is not in m, cm or mm. Set it again in one of those.")
        } else if session.project().calibration.scale_uncertainty().is_none() {
            Some(NO_SCALE)
        } else {
            None
        };
        let has_length = has_line && length_problem.is_none();

        let mut shared = 0;
        let mut meeting = None;
        if let ([one, other], [first, second]) = (&objects[..], &analyses[..]) {
            shared = shared_frames(first, second).len();
            if has_length && session.is_settled() {
                let object = |k: usize, object: &Listed, analysis| Object {
                    place: object.place,
                    // `Listed` lives as long as the session.
                    name: &objects[k].name,
                    analysis,
                    mass: masses[k].map(Weighed::measured),
                };
                let objects = [object(0, one, *first), object(1, other, *second)];
                let moment = Moment {
                    touch: own.touch,
                    apart: own.apart,
                };
                meeting = Some(look(session.project(), objects, moment));
            }
        }
        let enough = 2 * EACH_SIDE;
        let is_settled = session.is_settled();
        let has_points = analyses.first().is_some_and(|a| a.rows.len() >= enough);
        let is_found = meeting.as_ref().is_some_and(|meeting| {
            let sides = meeting.as_ref().map(|meeting| meeting.sides.is_ok());
            sides.unwrap_or(false)
        });
        let steps = vec![
            (Stage::Film, true),
            (Stage::Length, has_length),
            (Stage::One, is_settled && has_points),
            (Stage::Other, is_settled && shared >= enough),
            (
                Stage::Masses,
                masses.len() == 2 && masses.iter().all(Option::is_some),
            ),
            (Stage::Moment, is_found),
        ];
        let counts = analyses.iter().map(|analysis| analysis.rows.len());
        let pair = objects.into_iter().cloned().zip(counts).collect();
        Self {
            own,
            pair,
            is_crowded,
            steps,
            length_problem,
            shared,
            meeting,
        }
    }

    pub fn is_done(&self, stage: Stage) -> bool {
        self.steps.contains(&(stage, true))
    }

    /// What to do now.
    pub fn next(&self) -> Option<Stage> {
        let mut steps = self.steps.iter();
        steps.find(|(_, is_done)| !is_done).map(|(stage, _)| *stage)
    }

    /// The object that a step is about, if it has points already.
    pub fn object(&self, stage: Stage) -> Option<&(Listed, usize)> {
        match stage {
            Stage::One => self.pair.first(),
            Stage::Other => self.pair.get(1),
            _ => None,
        }
    }
}

/// What the table is made from, for any object with points.
fn analysis<'a>(session: &'a Session, object: &Listed) -> Option<&'a Analysis> {
    if session.chosen_object().number == object.number {
        return Some(session.analysis());
    }
    let mut others = session.other_analyses();
    let found = others.find(|(other, _)| other.number == object.number);
    found.map(|(_, analysis)| analysis)
}
