//! Limits on what a project holds of its models.
//!
//! Whether formulas make sense is for working them out to say. One that is half typed
//! must not keep a project from being saved.

use super::{TIMES, check_long_text, check_text, is_near, need};
use crate::expr::MAX_LENGTH;
use crate::motion::{ModelTrack, Motion, MotionModel, Motions, Start};
use crate::project::Clip;

/// More than anyone could tell apart in one picture.
const MOST: usize = 50;

/// Numbers in one model, with room for some that are not used.
const MOST_NUMBERS: usize = 100;

/// As far as squares are safe.
const LARGEST: f64 = 1e45;

pub(super) fn check(motions: &Motions, clip: &Clip) -> Result<(), String> {
    let Motions { models, tracks } = motions;
    need(
        models.len() <= MOST && tracks.len() <= MOST,
        "It has too many models.",
    )?;
    models.iter().try_for_each(|m| check_model(m, clip))?;
    tracks.iter().try_for_each(|t| check_track(t, clip))
}

fn check_model(model: &MotionModel, clip: &Clip) -> Result<(), String> {
    check_text(&model.name, "The name of a model")?;
    need(
        model.first <= model.last && model.last < clip.frames,
        "The frames of a model do not fit its video.",
    )?;
    need(
        model.numbers.len() <= MOST_NUMBERS,
        "A model has too many numbers.",
    )?;
    for number in &model.numbers {
        check_text(&number.name, "The name of a number")?;
        need(
            (-LARGEST..=LARGEST).contains(&number.value),
            "A number in a model is impossible.",
        )?;
    }
    if let Motion::Forces(forces) = &model.motion {
        need(forces.bodies.len() <= 2, "A model has too many bodies.")?;
        for body in &forces.bodies {
            check_text(&body.name, "The name of a body")?;
            if let Start::Object(name) = &body.start {
                check_text(name, "The name of an object")?;
            }
        }
    }
    let texts = model.texts();
    let mut texts = texts.iter().map(|formula| formula.text);
    texts.try_for_each(|text| check_long_text(text, "A formula", MAX_LENGTH))
}

fn check_track(track: &ModelTrack, clip: &Clip) -> Result<(), String> {
    check_text(&track.name, "The name of a model")?;
    check_model(&track.model, clip)?;
    let last = track.places.last_key_value();
    let mut places = track.places.values();
    need(
        last.is_none_or(|(frame, _)| *frame < clip.frames)
            && places.all(|p| TIMES.contains(&p.time) && is_near(p.pixel, clip)),
        "A position of a model is impossible.",
    )?;
    let times = || track.places.values().map(|p| p.time);
    need(
        times().zip(times().skip(1)).all(|(a, b)| a < b),
        "The positions of a model are not in order of time.",
    )
}
