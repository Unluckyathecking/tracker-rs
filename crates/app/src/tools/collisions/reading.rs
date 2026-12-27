//! What comes of a collision, with all there is to say about it.

use super::model::{Choice, Frames, Sides, mass, metres};
use super::seen::{Seen, analysis, seen};
use crate::model::{Listed, Session};
use std::collections::BTreeSet;
use tracker_core::analysis::beside_contact;
use tracker_core::bodies::{Body, BodyError, Collision, Span, collide, find_contact};
use tracker_core::geom::{Cov2, Measured};
use tracker_core::kinematics::Sample;

/// Said in place of every ± if any place was followed. [`collide`] takes the errors of
/// neighbours as separate, so its uncertainties would be too small.
pub const FOLLOWED: &str = "The uncertainty is not known, because neighbouring points of a \
                            followed object are often off together. So these numbers cannot \
                            show whether momentum or energy was kept. Points that are all \
                            marked by hand do get a ±.";

/// What stands in place of what ± leaves out, where there is none.
const SCALE: &str = "They are wrong too if the known length is nearer to the camera or further \
                     away than the objects, or if the lens bends the picture.";

/// Said when somebody chose the frames and the points show no clear contact to compare with.
const UNSEEN: &str = "The points do not show clearly when the objects touch. Look at the frames \
                      on each side yourself, and leave out any in which they touch already.";

/// Said when a marked bounce lies among the frames of a side.
const MARKED: &str = "A marked bounce lies among the frames";

/// What no video can show.
pub const PHYSICS: &str = "Momentum is only kept if nothing else pushes the objects along, so \
                           friction or a sloping bench changes it. If an object turns, follow its \
                           middle. The energy of its spin is left out.";

/// Cannot happen while [`super::model::why_not`] has nothing to say.
const GONE: &str = "Two objects with points and a known length are needed.";

pub struct Reading {
    pub objects: [Listed; 2],
    /// The frames in which both have a point, in order.
    pub shared: Vec<usize>,
    /// The frames used, or why none were found.
    pub sides: Result<Sides, String>,
    /// Whether they were found from the points and not chosen by anybody.
    pub is_suggested: bool,
    /// Whether any place was followed, so that no uncertainty can be shown.
    pub is_followed: bool,
    /// Nothing while a mass is missing or there are no frames to use.
    pub collision: Option<Result<Collision, String>>,
    /// Reasons to put something right before using the result.
    pub warnings: Vec<String>,
    /// What the ± covers and what it does not.
    pub about: String,
    pub notes: Vec<String>,
}

pub fn read(session: &Session) -> Result<Reading, String> {
    let ([one, other], chosen) = Choice::of(session)?.pair(session).ok_or(GONE)?;
    let objects = [one.clone(), other.clone()];
    let metres = metres(session).ok_or(GONE)?;
    let seen = [seen(session, one)?, seen(session, other)?];
    let shared = shared(&seen);
    let masses = [one, other].map(|object| mass(session, object));
    let bodies =
        |masses: [Measured; 2]| [0, 1].map(|k| body(&objects[k].name, masses[k], &seen[k], metres));
    let mut notes = Vec::new();
    // It looks at how they move, whatever their masses are.
    let contact = find_contact(&bodies([Measured::new(1.0, 0.0); 2]));
    let clear = contact.as_ref().map_err(Clone::clone).map(|contact| Sides {
        before: frames(&seen[0], contact.before),
        after: frames(&seen[0], contact.after),
    });
    let sides = chosen.map_or(clear.clone(), Ok);
    if let (None, Ok(contact)) = (chosen, contact) {
        notes.extend(contact.notes);
    }
    let sides = sides.map_err(|why| match why {
        BodyError::NoContact => "No clear collision was found. Move along the video to where \
                                 they touch, and say so below."
            .into(),
        why => why.to_string(),
    });
    let whole = sides.as_ref().ok().copied();
    let sides = sides.and_then(|sides| beside(session, &objects, sides, &shared));
    let is_cut = sides.as_ref().is_ok_and(|sides| Some(*sides) != whole);
    let cut = format!(
        "{MARKED}. Nothing is fitted across it, so only the frames between it and the contact \
         are used."
    );
    let collision = match (&sides, masses) {
        (Ok(sides), [Some(one), Some(other)]) => {
            let found = work_out(session, &bodies([one, other]), &seen[0], *sides);
            // Whoever is told that there are too few has to know why.
            Some(found.map_err(|why| if is_cut { format!("{why} {cut}") } else { why }))
        }
        _ => None,
    };
    notes.extend(is_cut.then_some(cut));
    let mut warnings = match &sides {
        Ok(sides) => warnings(session, &objects, &seen, *sides, clear.ok()),
        Err(_) => Vec::new(),
    };
    if let Some(Ok(collision)) = &collision {
        // Such as that one of them did not move evenly.
        let sides = collision.before.notes.iter().chain(&collision.after.notes);
        warnings.extend(sides.cloned());
        notes.extend(collision.notes.iter().cloned());
    }
    Ok(Reading {
        warnings,
        about: about(session, &objects, &seen),
        is_suggested: chosen.is_none(),
        is_followed: is_followed(&seen),
        objects,
        shared,
        sides,
        collision,
        notes,
    })
}

/// The frames of both sides that no marked bounce of either object parts from the contact.
fn beside(
    session: &Session,
    objects: &[Listed; 2],
    sides: Sides,
    shared: &[usize],
) -> Result<Sides, String> {
    let [Some(one), Some(other)] = [0, 1].map(|k| analysis(session, &objects[k])) else {
        return Ok(sides);
    };
    let of = |frames: Frames| {
        let from = shared.partition_point(|frame| *frame < frames.from);
        let to = shared.partition_point(|frame| *frame <= frames.to);
        &shared[from..to]
    };
    let all = [of(sides.before), of(sides.after)];
    let near = beside_contact([one, other], all);
    let cut = |side: usize, whole: Frames| match near[side] {
        // Chosen frames may have no points at all, which is told elsewhere.
        frames if frames.len() == all[side].len() => Ok(whole),
        [] => Err(format!(
            "{MARKED} {} the contact, and none beside it are left. Choose others below, or \
             change the marked bounce.",
            ["before", "after"][side]
        )),
        [one] => Ok(Frames {
            from: *one,
            to: *one,
        }),
        [first, .., last] => Ok(Frames {
            from: *first,
            to: *last,
        }),
    };
    Ok(Sides {
        before: cut(0, sides.before)?,
        after: cut(1, sides.after)?,
    })
}

fn shared([one, other]: &[Vec<Seen>; 2]) -> Vec<usize> {
    let other: BTreeSet<usize> = other.iter().map(|seen| seen.frame).collect();
    let frames = one.iter().map(|seen| seen.frame);
    frames.filter(|frame| other.contains(frame)).collect()
}

/// The core allows for as much friction as a bench has in metres.
fn body(name: &str, mass: Measured, seen: &[Seen], metres: f64) -> Body {
    let sample = |seen: &Seen| {
        let Sample {
            time,
            position,
            cov,
        } = seen.sample;
        let square = metres * metres;
        Sample {
            time,
            position: position * metres,
            cov: Cov2 {
                xx: cov.xx * square,
                xy: cov.xy * square,
                yy: cov.yy * square,
            },
        }
    };
    Body::new(name, mass, seen.iter().map(sample).collect())
}

/// The frames that a span begins and ends with.
fn frames(seen: &[Seen], span: Span) -> Frames {
    let at = |time: f64| {
        let away = |one: &&Seen| (one.sample.time - time).abs();
        let nearest = seen.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
        nearest.map_or(0, |one| one.frame)
    };
    Frames {
        from: at(span.from),
        to: at(span.to),
    }
}

/// The time from the first to the last point in these frames.
fn span(seen: &[Seen], frames: Frames) -> Option<Span> {
    let inside = seen.iter().filter(|one| frames.contain(one.frame));
    let mut times = inside.map(|one| one.sample.time);
    let from = times.next()?;
    let to = times.next_back().unwrap_or(from);
    Some(Span { from, to })
}

fn work_out(
    session: &Session,
    bodies: &[Body; 2],
    seen: &[Seen],
    sides: Sides,
) -> Result<Collision, String> {
    let scale = session.project().calibration.scale_uncertainty();
    let none = || format!("{} has no points in the frames chosen.", bodies[0].name);
    let before = span(seen, sides.before).ok_or_else(none)?;
    let after = span(seen, sides.after).ok_or_else(none)?;
    let found = collide(bodies, "m", before, after, scale.ok_or(GONE)?);
    found.map_err(|why| match why {
        BodyError::TooFewFrames { .. } => {
            format!("{why} Mark more of them, or film at more frames a second.")
        }
        why => why.to_string(),
    })
}

fn warnings(
    session: &Session,
    objects: &[Listed; 2],
    seen: &[Vec<Seen>; 2],
    sides: Sides,
    clear: Option<Sides>,
) -> Vec<String> {
    let reach = clear.map_or([false; 2], |clear| sides.reach_into(clear));
    let reach = ["before", "after"].into_iter().zip(reach);
    let reach = reach.filter(|(_, reaches)| *reaches).map(|(side, _)| {
        format!(
            "The frames used {side} the contact reach into it, as far as the points show. Their \
             speeds are not steady there, so the result may be wrong. Leave \
             out more frames beside the contact."
        )
    });
    // If a length or an object is wrong, nothing else matters.
    let mut told: Vec<String> = session.project().distance_doubt().into_iter().collect();
    for object in objects {
        let doubts = analysis(session, object).map_or(&[][..], |analysis| &analysis.doubts);
        let doubts = doubts.iter().filter(|doubt| doubt.is_warning());
        told.extend(doubts.map(|doubt| format!("{}: {doubt}", object.name)));
    }
    told.extend(reach);
    if clear.is_none() {
        told.push(UNSEEN.into());
    }
    for (object, seen) in objects.iter().zip(seen) {
        let name = &object.name;
        let to_check = session.project().to_check(object.place);
        let used = |frame: &&usize| sides.before.contain(**frame) || sides.after.contain(**frame);
        match to_check.iter().filter(used).count() {
            0 => {}
            1 => told.push(format!(
                "{name}: 1 place used here has not been checked, so the result may be wrong."
            )),
            count => told.push(format!(
                "{name}: {count} places used here have not been checked, so the result may be \
                 wrong."
            )),
        }
        for (side, frames) in [("before", sides.before), ("after", sides.after)] {
            let inside = seen.iter().filter(|one| frames.contain(one.frame));
            let clicks: BTreeSet<Option<u32>> = inside.map(|one| one.run).collect();
            // Places that were all put by hand each have the error of their own click.
            if clicks.len() > 1 {
                told.push(format!(
                    "{name} was clicked again in the frames used {side} the contact. Each click \
                     can be a little off, and the result does not allow for that."
                ));
            }
        }
    }
    told
}

fn is_followed(seen: &[Vec<Seen>; 2]) -> bool {
    seen.iter().flatten().any(|one| one.run.is_some())
}

fn about(session: &Session, objects: &[Listed; 2], seen: &[Vec<Seen>; 2]) -> String {
    let covered = "± allows for small errors in placing the points and the known length, and for \
                   the ± of the masses.";
    if is_followed(seen) {
        return SCALE.into();
    }
    let mut told = vec![covered.to_owned()];
    for object in objects {
        if mass(session, object).is_some_and(|mass| mass.sigma == 0.0) {
            let name = &object.name;
            told.push(format!(
                "The mass of {name} has no ±, so it is taken as exact."
            ));
        }
    }
    // The same for both.
    if let Some(analysis) = analysis(session, &objects[0]) {
        told.push(analysis.not_covered.clone());
        told.push(analysis.beyond_uncertainties());
    }
    told.join(" ")
}
