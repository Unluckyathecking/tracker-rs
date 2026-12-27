//! Conservation of momentum: two trolleys or balls that collide.
//!
//! It fits no curve, so it is no [`Practical`](super::Practical). The physics is that of
//! [`crate::bodies`]. Here is what to say and do, which frames to use, and what may be said
//! of the result.

mod points;

use super::HALF;
use crate::analysis::Analysis;
use crate::bodies::{Body, BodyError, Collision, Span, Verdict, collide, find_contact};
use crate::geom::Measured;
use crate::kinematics::Vector;
use crate::project::Project;
use points::{Place, places};

/// Names it in a project file, so it can never change.
pub const KEY: &str = "momentum";
pub const NAME: &str = "Conservation of momentum";
pub const ABOUT: &str = "Let two trolleys or balls collide, and compare the momentum before and \
    after.";

pub const FILM: &[&str] = &[
    "Use a level track. A trolley that is let go on it must not start to roll by itself.",
    "Give both a push and take your hands away well before they meet.",
    "Film from the side, with the whole track in the picture. Both have to be seen for 10 \
     frames or more before they meet, and 10 after.",
    "Put a mark on each one, in a colour of its own. Weigh each as it runs, with its load.",
];

/// How the result is worked out, and what that takes for granted.
pub const HOW: &str = "Straight lines through the points give the velocity of each object just \
    before and just after they touch. Momentum is p = m v, added up for both, and kinetic \
    energy is ½ m v². Friction is allowed for up to about 0.15 m s⁻², as on a level bench. \
    The energy of anything that spins is left out.";

pub const EQUATION: &str = "m₁v₁ + m₂v₂ before = m₁v₁ + m₂v₂ after";

/// What usually makes the momentum differ, although nothing is wrong with the law.
pub const REASONS: &[&str] = &[
    "Friction slows the objects down, also while they touch.",
    "The track is tilted, so that gravity speeds up or slows down both.",
    "A mass is wrong, or a load was put on after the weighing.",
    "They touched between two frames, or a frame in which they touch is among those used. Leave \
     out one more frame on each side, and see if the difference stays.",
];

/// Frames that each side of the collision needs at least, with both objects in them.
pub const EACH_SIDE: usize = 5;

/// One of the two objects.
#[derive(Clone, Copy, Debug)]
pub struct Object<'a> {
    /// Its place in the project.
    pub place: usize,
    pub name: &'a str,
    /// What the project gives for it.
    pub analysis: &'a Analysis,
    /// In kilograms, once it is typed.
    pub mass: Option<Measured>,
}

/// What somebody has said about the collision. The rest is found from the points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    /// A frame in which they touch.
    pub touch: Option<usize>,
    /// How many more frames to leave out on each side of it.
    pub apart: usize,
}

/// The first and the last frame used on each side of the collision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sides {
    pub before: [usize; 2],
    pub after: [usize; 2],
}

/// What this clip says about the momentum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The ± is not known, so nothing can be said.
    NotKnown,
    /// Something has to be put right first.
    TooEarly,
    /// The difference is within its ±.
    Within,
    /// The same, but the ± is so wide that it says little.
    TooWide,
    /// The difference is larger than its ±.
    Beyond,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub collision: Collision,
    pub answer: Answer,
}

/// Everything there is to know about the collision so far.
#[derive(Clone, Debug, PartialEq)]
pub struct Meeting {
    /// The frames with a point of each, in order.
    pub shared: Vec<usize>,
    /// The frames to measure from, or why there are none.
    pub sides: Result<Sides, String>,
    /// Whether another frame can be left out on each side.
    pub has_more: bool,
    /// Whether any place was followed, so that no ± is known.
    pub is_followed: bool,
    /// `None` until both masses are typed and there are frames to measure from.
    pub outcome: Option<Result<Outcome, String>>,
    /// What can put the result out by more than its ±.
    pub doubts: Vec<String>,
    /// What else to know. It stretches both sides alike.
    pub warnings: Vec<String>,
}

impl Sides {
    /// The used frames next to the collision.
    pub fn gap(&self) -> [usize; 2] {
        [self.before[1], self.after[0]]
    }

    fn uses(&self, frame: usize) -> bool {
        [self.before, self.after]
            .iter()
            .any(|[from, to]| (from..=to).contains(&&frame))
    }

    /// The frames on either side of the one in which they touch. They may touch in the ones
    /// next to it too, so those are left out as well.
    fn around(touch: usize, shared: &[usize]) -> Option<Self> {
        let (before, from) = shared.split_at(shared.partition_point(|frame| *frame < touch));
        let after = &from[from.partition_point(|frame| *frame == touch)..];
        let (before, after) = (before.split_last()?.1, after.split_first()?.1);
        Some(Self {
            before: [*before.first()?, *before.last()?],
            after: [*after.first()?, *after.last()?],
        })
    }

    /// With this many frames fewer on each side, next to the collision. As many as each side
    /// needs always stay.
    fn apart(self, by: usize, shared: &[usize]) -> (Self, bool) {
        let used = |[from, to]: [usize; 2]| -> Vec<usize> {
            let inside = shared.iter().filter(|frame| (from..=to).contains(frame));
            inside.copied().collect()
        };
        let (before, after) = (used(self.before), used(self.after));
        let spare = before.len().min(after.len()).saturating_sub(EACH_SIDE);
        let by_now = by.min(spare);
        let sides = Self {
            before: [self.before[0], before[before.len() - 1 - by_now]],
            after: [after[by_now], self.after[1]],
        };
        (sides, by < spare)
    }
}

/// The frames that have a point of each object.
pub fn shared_frames(one: &Analysis, other: &Analysis) -> Vec<usize> {
    let mut rest = other.rows.iter().map(|row| row.frame).peekable();
    let frames = one.rows.iter().map(|row| row.frame);
    let is_there = |frame: &usize| {
        while rest.next_if(|other| other < frame).is_some() {}
        rest.peek() == Some(frame)
    };
    frames.filter(is_there).collect()
}

/// Look at two objects of a project. Fails if there is no known length that will do.
pub fn look(
    project: &Project,
    objects: [Object<'_>; 2],
    moment: Moment,
) -> Result<Meeting, String> {
    let metres = super::metres(project.calibration.unit());
    let metres = metres.ok_or("This needs a known length in m, cm or mm first.")?;
    let scale = project.calibration.scale_uncertainty().ok_or(NO_SCALE)?;
    let shared = shared_frames(objects[0].analysis, objects[1].analysis);
    let places = [
        places(project, &objects[0], &shared, metres)?,
        places(project, &objects[1], &shared, metres)?,
    ];
    let bodies = |masses: [Measured; 2]| {
        [0, 1].map(|k| {
            let track = places[k].iter().map(|place| place.sample).collect();
            Body::new(objects[k].name, masses[k], track)
        })
    };
    // It looks at how they move, whatever their masses are.
    let contact = find_contact(&bodies([Measured::new(1.0, 0.0); 2]));
    let seen = contact.as_ref().ok().map(|contact| Sides {
        before: frames(&places[0], contact.before),
        after: frames(&places[0], contact.after),
    });
    let sides = match moment.touch {
        Some(touch) => Sides::around(touch, &shared).ok_or_else(|| {
            "There are too few points on one side of the frame in which they touch.".to_owned()
        }),
        None => seen.ok_or_else(|| match contact {
            Err(why) if why != BodyError::NoContact => why.to_string(),
            _ => NOT_FOUND.into(),
        }),
    };
    let mut has_more = false;
    let sides = sides.map(|sides| {
        let (sides, more) = sides.apart(moment.apart, &shared);
        has_more = more;
        sides
    });

    let is_followed = places.iter().flatten().any(|place| place.is_followed);
    let mut doubts = Vec::new();
    let mut outcome = None;
    if let Ok(sides) = sides {
        doubts = doubts_about(project, &objects, &places, sides, seen);
        if let [Some(one), Some(other)] = objects.map(|object| object.mass) {
            let [before, after] = [sides.before, sides.after].map(|side| span(&places[0], side));
            let found = collide(&bodies([one, other]), "m", before, after, scale);
            outcome = Some(found.map_err(|why| match why {
                BodyError::TooFewFrames { .. } => {
                    format!("{why} Mark more of them, or film at more frames a second.")
                }
                why => why.to_string(),
            }));
        }
    }
    let outcome = outcome.map(|found| {
        found.map(|collision| {
            // Such as that one of them did not move evenly.
            let uneven = collision.before.notes.iter().chain(&collision.after.notes);
            doubts.extend(uneven.cloned());
            let answer = answer(&collision, is_followed, !doubts.is_empty());
            Outcome { collision, answer }
        })
    });
    let warnings = project.distance_doubt().into_iter();
    let warnings = warnings.chain(project.speed_doubt().map(str::to_owned));
    let mut warnings: Vec<String> = warnings.collect();
    if moment.touch.is_some() && seen.is_none() {
        warnings.push(UNSEEN.into());
    }
    Ok(Meeting {
        shared,
        sides,
        has_more,
        is_followed,
        outcome,
        doubts,
        warnings,
    })
}

/// Why a known length may not do for this practical.
pub const NO_SCALE: &str = "This does not work yet with marks along a ruler or a corrected \
    picture. Set a known length with two ends instead.";
const NOT_FOUND: &str = "The points do not show clearly when the objects collide. Go to a frame \
    in which they touch, and say so here.";
const UNSEEN: &str = "The points do not show clearly when they touch, so nobody can check the \
    frame you chose. Look at the frames beside it yourself.";

fn answer(collision: &Collision, is_followed: bool, is_doubtful: bool) -> Answer {
    match collision.momentum {
        _ if is_followed => Answer::NotKnown,
        _ if is_doubtful => Answer::TooEarly,
        Verdict::Agree => Answer::Within,
        Verdict::AgreeLoosely => Answer::TooWide,
        Verdict::Differ => Answer::Beyond,
    }
}

fn doubts_about(
    project: &Project,
    objects: &[Object<'_>; 2],
    places: &[Vec<Place>; 2],
    sides: Sides,
    seen: Option<Sides>,
) -> Vec<String> {
    let mut told = Vec::new();
    for object in objects {
        let doubts = object.analysis.doubts.iter();
        let doubts = doubts.filter(|doubt| doubt.is_warning());
        told.extend(doubts.map(|doubt| format!("{}: {doubt}", object.name)));
        let to_check = project.to_check(object.place).into_iter();
        let count = to_check.filter(|frame| sides.uses(*frame)).count();
        if count > 0 {
            let what = match count {
                1 => "1 place used here has".into(),
                count => format!("{count} places used here have"),
            };
            told.push(format!(
                "{}: {what} not been checked, so the result may be wrong.",
                object.name
            ));
        }
    }
    let [last, first] = sides.gap();
    if let Some([clear_last, clear_first]) = seen.map(|seen| seen.gap())
        && (last > clear_last || first < clear_first)
    {
        told.push(
            "Some of the frames used are part of the collision, as far as the points show. Leave \
             out one more frame on each side."
                .into(),
        );
    }
    for (object, places) in objects.iter().zip(places) {
        for side in [sides.before, sides.after] {
            let [from, to] = side;
            let inside = places.iter().filter(|p| (from..=to).contains(&p.frame));
            let mut runs = inside.map(|place| place.run);
            let first = runs.next();
            if runs.any(|run| Some(run) != first) {
                told.push(format!(
                    "{} was clicked again in the frames used here. Each click can be a little \
                     off, and that looks like a change of speed.",
                    object.name
                ));
                break;
            }
        }
    }
    told
}

/// The frames that a span begins and ends with.
fn frames(places: &[Place], span: Span) -> [usize; 2] {
    [span.from, span.to].map(|time| {
        let away = |place: &&Place| (place.sample.time - time).abs();
        let nearest = places.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
        nearest.map_or(0, |place| place.frame)
    })
}

/// The time of the first and the last of these frames, which both have a point.
fn span(places: &[Place], side: [usize; 2]) -> Span {
    let [from, to] = side.map(|frame| {
        let place = places.iter().find(|place| place.frame == frame);
        place.map_or(0.0, |place| place.sample.time)
    });
    Span { from, to }
}

impl Outcome {
    /// What the difference means, in a sentence or two. Only [`Answer::Within`] says that
    /// momentum is conserved as far as anybody can see.
    pub fn sentence(&self) -> &'static str {
        match self.answer {
            Answer::NotKnown => {
                "The ± is not known, because the program followed an object, and then \
                 neighbouring points are often off together. So this cannot show whether \
                 momentum is conserved. Mark both objects by hand in every frame used to get a ±."
            }
            Answer::TooEarly => {
                "It is too early to say whether momentum is conserved. First put right what the \
                 warnings here say."
            }
            Answer::Within => {
                "The difference is within its ±, so this clip agrees with conservation of \
                 momentum."
            }
            Answer::TooWide => {
                "The difference is within its ±, but that ± is so wide that a real loss could \
                 hide in it. So this clip cannot show whether momentum is conserved."
            }
            Answer::Beyond => {
                "The difference is larger than its ±, so momentum did not come out the same \
                 before and after. Look for the reason below. Chance alone does this about once \
                 in 20 clips."
            }
        }
    }

    /// Said if the ± beside one direction seems to say something else than the sentence.
    pub fn both_ways(&self) -> Option<&'static str> {
        let is_beyond = |m: Measured| m.value.abs() > HALF * m.sigma;
        let Vector { x, y } = self.collision.momentum_change;
        let seems = is_beyond(x) || is_beyond(y);
        let is = match self.answer {
            Answer::NotKnown | Answer::TooEarly => return None,
            Answer::Within | Answer::TooWide => false,
            Answer::Beyond => true,
        };
        (seems != is).then_some(
            "Both directions are judged together, and without the error of the known length, \
             which is the same before and after. So the ± of one direction alone can seem to say \
             something else.",
        )
    }

    /// What became of the kinetic energy.
    pub fn energy_sentence(&self) -> &'static str {
        let is_gain = self.collision.kinetic_energy.change.value > 0.0;
        match (self.answer, self.collision.energy) {
            (Answer::NotKnown | Answer::TooEarly, _) => "",
            (_, Verdict::Differ) if is_gain => {
                "There is more of it after than before. A collision alone cannot do that, unless \
                 a spring or a magnet pushed. Check the masses and the points."
            }
            (_, Verdict::Differ) => {
                "That is more than its ±. In most collisions some of it turns into heat and \
                 sound, also when momentum is conserved."
            }
            (_, Verdict::Agree) => "That is within its ±, so no loss shows.",
            (_, Verdict::AgreeLoosely) => {
                "That is within its ±, but the ± is wide enough to hide a real loss."
            }
        }
    }
}

#[cfg(test)]
mod tests;
