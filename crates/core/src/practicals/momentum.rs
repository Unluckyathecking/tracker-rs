//! Conservation of momentum: two trolleys or balls that collide.
//!
//! It fits no curve, so it is no [`Practical`](super::Practical). The physics is that of
//! [`crate::bodies`]. Here is what to say and do, which frames to use, and what may be said
//! of the result.

mod knock;
mod points;

use super::HALF;
use crate::analysis::{Analysis, beside_contact};
use crate::bodies::{Body, BodyError, Collision, Contact, Span, Verdict, collide, find_contact};
use crate::geom::Measured;
use crate::kinematics::{Sample, Vector};
use crate::project::Project;
use knock::before_a_knock;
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
    /// How many more frames with a point of each are needed before and after the one in which
    /// somebody said that they touch.
    pub lacking: [usize; 2],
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
    /// How the frames were chosen, and what the comparison takes for granted.
    pub notes: Vec<String>,
}

/// The frames in which nothing but the collision happens.
struct Nearby {
    sides: Sides,
    is_shorter: bool,
    /// So close to the collision that there are too few frames without it.
    is_knocked_at_once: bool,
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
    /// next to it too, so those are left out as well. Or else how many each side lacks.
    fn around(touch: usize, shared: &[usize]) -> Result<Self, [usize; 2]> {
        let (before, from) = shared.split_at(shared.partition_point(|frame| *frame < touch));
        let after = &from[from.partition_point(|frame| *frame == touch)..];
        let before = &before[..before.len().saturating_sub(1)];
        let after = after.get(1..).unwrap_or_default();
        let lacking = [before, after].map(|side| EACH_SIDE.saturating_sub(side.len()));
        if lacking != [0, 0] {
            return Err(lacking);
        }
        let ends = |side: &[usize]| [side[0], side[side.len() - 1]];
        Ok(Self {
            before: ends(before),
            after: ends(after),
        })
    }

    /// Without what a marked bounce of either object parts from the collision, and the first and
    /// the last frame that could be used then. Or why too little is left.
    fn beside(
        self,
        objects: [&Analysis; 2],
        shared: &[usize],
    ) -> Result<(Self, (usize, usize)), String> {
        let before = &shared[..shared.partition_point(|frame| *frame <= self.before[1])];
        let after = &shared[shared.partition_point(|frame| *frame < self.after[0])..];
        let [before, after] = beside_contact(objects, [before, after]);
        let kept = |side: [usize; 2], frames: &[usize]| -> Vec<usize> {
            let used = frames.iter().copied();
            used.filter(|frame| (side[0]..=side[1]).contains(frame))
                .collect()
        };
        let (early, late) = (kept(self.before, before), kept(self.after, after));
        let counts = [self.before, self.after].map(|side| kept(side, shared).len());
        let mut lacking = [0, 0];
        for (k, side) in [&early, &late].into_iter().enumerate() {
            if side.len() < counts[k] {
                lacking[k] = EACH_SIDE.saturating_sub(side.len());
            }
        }
        if lacking != [0, 0] {
            return Err(format!("{} {CUT_SHORT}", too_few(lacking)));
        }
        let ends = |side: &[usize]| [side[0], side[side.len() - 1]];
        let sides = Self {
            before: ends(&early),
            after: ends(&late),
        };
        Ok((sides, (before[0], after[after.len() - 1])))
    }

    /// Without the frames further out in which something else happened, such as a knock at
    /// the end of the track. `is_uneven` looks at the motion on each side.
    fn nearby(self, places: &[Vec<Place>; 2], is_uneven: impl Fn(Self) -> [bool; 2]) -> Nearby {
        /// In fewer frames than this, noise looks uneven too often.
        const START: usize = 10;
        let used = |[from, to]: [usize; 2]| {
            let inside = |place: &&Place| (from..=to).contains(&place.frame);
            [0, 1].map(|k| {
                let track = places[k].iter().filter(inside);
                track.copied().collect::<Vec<Place>>()
            })
        };
        // Counted from the collision.
        let mut early = used(self.before);
        early.iter_mut().for_each(|track| track.reverse());
        let tracks = [early, used(self.after)];
        let with = |counts: [usize; 2]| {
            let frame = |side: usize, place: usize| tracks[side][0][place].frame;
            Self {
                before: [frame(0, counts[0] - 1), frame(0, 0)],
                after: [frame(1, 0), frame(1, counts[1] - 1)],
            }
        };
        let (mut kept, mut is_shorter, mut is_knocked_at_once) = ([EACH_SIDE; 2], false, false);
        for (k, tracks) in tracks.iter().enumerate() {
            let mut all = tracks[0].len();
            // An earlier one can hide behind the clearest.
            while let Some(before) = tracks
                .iter()
                .filter_map(|track| before_a_knock(&track[..all]))
                .min_by_key(|before| before.surely)
            {
                is_shorter = true;
                is_knocked_at_once |= before.likely < EACH_SIDE;
                all = before.surely.clamp(EACH_SIDE, all);
                if all == EACH_SIDE {
                    break;
                }
            }
            let mut count = START.min(all);
            kept[k] = loop {
                let mut counts = [EACH_SIDE; 2];
                counts[k] = count;
                // It shows only once it has done some harm, and half of that length is safe.
                if is_uneven(with(counts))[k] {
                    is_shorter = true;
                    break (count / 2).max(EACH_SIDE);
                }
                if count == all {
                    break all;
                }
                count = (count + count.div_ceil(4)).min(all);
            };
        }
        Nearby {
            sides: with(kept),
            is_shorter,
            is_knocked_at_once,
        }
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
    // How they move is the same whatever their masses are.
    let alike = bodies([Measured::new(1.0, 0.0); 2]);
    let is_uneven = |sides: Sides| {
        let [before, after] = [sides.before, sides.after].map(|side| span(&places[0], side));
        let found = collide(&alike, "m", before, after, scale);
        found.map_or([false; 2], |found| {
            [found.before, found.after].map(|side| !side.notes.is_empty())
        })
    };
    let first = find_contact(&alike);
    let nearest = |contact: &Contact| {
        let [frame, _] = frames(
            &places[0],
            Span {
                from: contact.time,
                to: contact.time,
            },
        );
        frame
    };
    // A knock later on can hide the collision, or be taken for a part of it. So it is looked
    // for again without that.
    let touch = moment.touch.or(first.as_ref().ok().map(nearest));
    let analyses = objects.map(|object| object.analysis);
    // Nothing is fitted across another bounce that is marked.
    let near = |touch: usize| {
        let (before, from) = shared.split_at(shared.partition_point(|frame| *frame < touch));
        let after = &from[from.partition_point(|frame| *frame == touch)..];
        beside_contact(analyses, [before, after]).concat()
    };
    let around = touch.map(|touch| Sides::around(touch, &near(touch)));
    let again = around.and_then(Result::ok).and_then(|sides| {
        let Sides { before, after } = sides.nearby(&places, is_uneven).sides;
        let Span { from, to } = span(&places[0], [before[0], after[1]]);
        let mut near = alike.clone();
        for body in &mut near {
            let is_near = |sample: &Sample| (from..=to).contains(&sample.time);
            body.track.retain(is_near);
        }
        find_contact(&near).ok()
    });
    let contact = again.map_or(first, Ok);
    let seen = contact.as_ref().ok().map(|contact| Sides {
        before: frames(&places[0], contact.before),
        after: frames(&places[0], contact.after),
    });
    let mut lacking = [0, 0];
    let whole = shared.first().copied().zip(shared.last().copied());
    // The furthest frames that could be used on both sides.
    let mut reach = whole;
    let sides = match moment.touch {
        Some(touch) => {
            let near = near(touch);
            reach = near.first().copied().zip(near.last().copied());
            Sides::around(touch, &near).map_err(|lack| {
                lacking = lack;
                let too_few = too_few(lack);
                match Sides::around(touch, &shared) {
                    Err(whole) if whole == lack => too_few,
                    _ => format!("{too_few} {CUT_SHORT}"),
                }
            })
        }
        None => match seen {
            Some(sides) => sides.beside(analyses, &shared).map(|(near, ends)| {
                reach = Some(ends);
                near
            }),
            None => Err(match &contact {
                Err(why) if *why != BodyError::NoContact => why.to_string(),
                _ => NOT_FOUND.into(),
            }),
        },
    };
    let mut has_more = false;
    let (mut notes, mut is_knocked_at_once) = (Vec::new(), false);
    let sides = sides.map(|sides| {
        let (sides, more) = sides.apart(moment.apart, &shared);
        has_more = more;
        if moment.touch.is_none() {
            notes.extend(contact.iter().flat_map(|contact| contact.notes.clone()));
        }
        let nearby = sides.nearby(&places, is_uneven);
        let is_shorter = match moment.touch {
            Some(_) => nearby.is_shorter,
            None => Some((nearby.sides.before[0], nearby.sides.after[1])) != reach,
        };
        if notes.is_empty() {
            notes.extend(is_shorter.then(|| SHORTER.to_owned()));
        }
        // Only if it is the mark that ends a side.
        if let (Some(whole), Some(reach)) = (whole, reach)
            && ((reach.0 != whole.0 && nearby.sides.before[0] == reach.0)
                || (reach.1 != whole.1 && nearby.sides.after[1] == reach.1))
        {
            notes.push(MARKED.to_owned());
        }
        is_knocked_at_once = nearby.is_knocked_at_once;
        nearby.sides
    });

    let is_followed = places.iter().flatten().any(|place| place.is_followed);
    let mut doubts = Vec::new();
    let mut outcome = None;
    if let Ok(sides) = sides {
        doubts = doubts_about(project, &objects, &places, sides, seen);
        doubts.extend(is_knocked_at_once.then(|| AT_ONCE.to_owned()));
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
            notes.extend(collision.notes.iter().cloned());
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
        lacking,
        has_more,
        is_followed,
        outcome,
        doubts,
        warnings,
        notes,
    })
}

fn too_few(lacking: [usize; 2]) -> String {
    let side = match lacking {
        [_, 0] => "before",
        [0, _] => "after",
        _ => "before and after",
    };
    format!(
        "There are too few points {side} the frame in which they touch. Each side needs \
         {EACH_SIDE} frames with a point of both, and the frame right beside it does not count."
    )
}

/// Why a known length may not do for this practical.
pub const NO_SCALE: &str = "This does not work yet with marks along a ruler or a corrected \
    picture. Set a known length with two ends instead.";
const NOT_FOUND: &str = "The points do not show clearly when the objects collide. Go to a frame \
    in which they touch, and say so here.";
const SHORTER: &str = "Further from the collision they do not move evenly, such as when one hits \
    the end of the track. Only the nearer frames are used.";
const CUT_SHORT: &str = "Frames past another marked bounce do not count.";
const MARKED: &str = "Another bounce is marked further from the collision. Nothing is fitted across it, so only the \
    frames between the two are used.";
const AT_ONCE: &str = "One of them suddenly changes its speed right beside the collision, so too \
    few frames are left without that. Check the moment of the collision and the points near it.";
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
                 before and after. Look for the reason below."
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
