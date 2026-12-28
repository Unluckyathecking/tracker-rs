//! Whether a project makes sense, whoever wrote it.
//!
//! The limits are far wider than anything filmed. They are there because larger
//! numbers overflow when squared, and a result made from one looks like any other.

use super::{Clip, FitChoice, Mark, Note, Project, TrackedObject, room};
use crate::calibration::{Calibration, MOST_MARKS, MOST_ON_EDGE, Scale};
use crate::geom::{Cov2, Point};
use crate::track::Block;
use serde::de::{Deserializer, Error, SeqAccess, Visitor};
use std::collections::BTreeMap;
use std::fmt;
use std::ops::RangeInclusive;

/// The largest picture side the program reads.
const MAX_SIDE: usize = 16_384;

/// Frames a second, from one in thirty years to light crossing an atom.
pub(super) const RATES: RangeInclusive<f64> = 1e-9..=1e18;

/// Thirty years either way.
const TIMES: RangeInclusive<f64> = -1e9..=1e9;

/// In whatever unit was chosen.
const LENGTHS: RangeInclusive<f64> = 1e-18..=1e18;

/// Kilograms, from an electron to a galaxy.
const MASSES: RangeInclusive<f64> = 1e-31..=1e45;

/// How far outside the picture a point can be, in pictures.
const OUTSIDE: f64 = 10.0;

/// Characters in a name or a unit, as many as the name of a file can have.
pub const LONGEST: usize = 255;

/// The window shows far fewer. An object takes much more memory than its text.
const MOST_OBJECTS: usize = 1000;

pub(super) const TOO_MANY: &str = "It has too many objects.";

/// Read the objects, and stop at the first one too many.
pub(super) fn objects<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<TrackedObject>, D::Error> {
    from.deserialize_seq(Objects)
}

struct Objects;

impl<'de> Visitor<'de> for Objects {
    type Value = Vec<TrackedObject>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a list of objects")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut from: A) -> Result<Self::Value, A::Error> {
        let mut all = Vec::new();
        while let Some(object) = from.next_element()? {
            if all.len() == MOST_OBJECTS {
                return Err(A::Error::custom(TOO_MANY));
            }
            all.push(object);
        }
        Ok(all)
    }
}

/// What is wrong with a project, in words.
pub(super) fn check(project: &Project) -> Result<(), String> {
    let clip = &project.clip;
    check_text(&clip.name, "The name of its video")?;
    check_text(&project.calibration.unit, "Its unit of length")?;
    let side = 1..=MAX_SIDE;
    need(
        side.contains(&clip.width) && side.contains(&clip.height) && clip.frames > 0,
        "The size of its video is impossible.",
    )?;
    need(
        clip.rate == 0.0 || RATES.contains(&clip.rate),
        "The frame rate of its video is impossible.",
    )?;
    need(
        (project.pictures.as_ref()).is_none_or(|pictures| pictures.count() == Some(clip.frames)),
        "The numbers of its pictures are impossible.",
    )?;
    need(
        project.filmed_at.is_none_or(|rate| RATES.contains(&rate)),
        "The rate it was filmed at is impossible.",
    )?;
    need(
        project.time_origin.is_none_or(|t| TIMES.contains(&t)),
        "The time it counts from is impossible.",
    )?;
    need(
        project
            .range
            .is_none_or(|r| r.start <= r.end && r.end < clip.frames),
        "Its first and last frames do not fit its video.",
    )?;
    need(
        is_sound_calibration(&project.calibration, clip),
        "Its scale or axes are impossible.",
    )?;
    check_notes(&project.notes, clip)?;
    if let Some(camera) = &project.camera {
        super::moving::check(camera, clip)?;
    }
    room::check(&project.tools)?;
    need(project.objects.len() <= MOST_OBJECTS, TOO_MANY)?;
    project
        .objects
        .iter()
        .try_for_each(|object| check_object(object, clip))
}

fn check_notes(notes: &BTreeMap<usize, Note>, clip: &Clip) -> Result<(), String> {
    need(
        notes.keys().all(|frame| *frame < clip.frames),
        "It has a note on a frame that its video does not have.",
    )?;
    need(
        notes.values().all(|note| TIMES.contains(&note.time)),
        "The time of a note is impossible.",
    )?;
    notes
        .values()
        .try_for_each(|note| check_text(&note.text, "A note"))
}

pub(super) fn need(good: bool, problem: &str) -> Result<(), String> {
    good.then_some(()).ok_or_else(|| problem.to_owned())
}

/// Every text that a project holds has to pass this, because it may end up on a
/// screen or in a table. The message must not repeat it.
pub(super) fn check_text(text: &str, what: &str) -> Result<(), String> {
    if text.chars().count() > LONGEST {
        return Err(format!("{what} is too long."));
    }
    if text.contains(is_unseen) {
        return Err(format!("{what} has a character in it that cannot be seen."));
    }
    Ok(())
}

/// A name in quotes, cut short so that it stays on one line.
pub fn quoted(text: &str) -> String {
    const MOST: usize = 30;
    let whole = format!("{text:?}");
    match whole.char_indices().nth(MOST) {
        Some((end, _)) => format!("{}…\"", &whole[..end]),
        None => whole,
    }
}

/// Text from elsewhere with whatever [`check_text`] refuses replaced or cut off.
pub(crate) fn cleaned(text: &str) -> String {
    let clean = |c| if is_unseen(c) { '\u{fffd}' } else { c };
    text.chars().map(clean).take(LONGEST).collect()
}

/// Whether a character gives orders to a screen, or changes how the text around it
/// looks without being seen.
///
/// Some that cannot be seen are part of how people write, and stay. Persian, Hindi
/// and emoji need joiners, brackets in Arabic and Hebrew need a mark beside them,
/// and the flag of Scotland is spelled in invisible letters.
pub fn is_unseen(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{ad}' | '\u{180e}' | '\u{200b}' | '\u{feff}' | '\u{e0001}'
            // Ends of lines, and changes of direction that last.
            | '\u{2028}'..='\u{202e}'
            // Joins and signs without a shape, and more changes of direction.
            | '\u{2060}'..='\u{206f}'
            // Notes between the lines.
            | '\u{fff9}'..='\u{fffb}'
        )
}

/// A scale can still be of no use, as when both its ends are in one place. That is
/// for `Calibration::mapping` to say.
fn is_sound_calibration(calibration: &Calibration, clip: &Clip) -> bool {
    let lens = calibration.lens;
    let near = |points: &[Point]| points.iter().all(|p| is_near(*p, clip));
    let scale = match calibration.scale {
        None => true,
        Some(Scale::Line { a, b, length }) => near(&[a, b]) && LENGTHS.contains(&length),
        Some(Scale::Rectangle {
            corners,
            width,
            height,
        }) => near(&corners) && LENGTHS.contains(&width) && LENGTHS.contains(&height),
    };
    // Marks out of order or unevenly spaced are for `Calibration::mapping` to refuse,
    // as that can say which it is, and a student may yet put them right.
    let marks = &calibration.marks_between;
    let is_line = matches!(calibration.scale, Some(Scale::Line { .. }));
    let marked = is_line && lens.bulge == 0.0 && marks.len() + 2 <= MOST_MARKS && near(marks);
    // The bulge must be the one that the edge gives, or its uncertainty would be of something
    // else.
    let edge = &calibration.edge;
    let from_edge = || calibration.lens.from_straight_edge(edge);
    let edged = marks.is_empty()
        && edge.len() <= MOST_ON_EDGE
        && near(edge)
        && from_edge().is_some_and(|found| (found.bulge - lens.bulge).abs() < 1e-3);
    scale
        && (marks.is_empty() || marked)
        && (edge.is_empty() || edged)
        && near(&[lens.centre])
        && calibration.origin.is_none_or(|p| is_near(p, clip))
        && (1e-3..=1e6).contains(&lens.half_diagonal)
        && (-10.0..=10.0).contains(&lens.bulge)
        && (-1e6..=1e6).contains(&calibration.angle)
}

fn check_object(object: &TrackedObject, clip: &Clip) -> Result<(), String> {
    check_text(&object.name, "The name of an object")?;
    let last = [
        object.marks.last_key_value().map(|(frame, _)| frame),
        object.missed.last(),
        object.left_out.last(),
        object.to_check.last(),
        object.moved_together.last(),
    ];
    need(
        last.into_iter().flatten().all(|f| *f < clip.frames),
        "It mentions a frame that its video does not have.",
    )?;
    need(
        object
            .mass
            .is_none_or(|m| MASSES.contains(&m.value) && (0.0..=*MASSES.end()).contains(&m.sigma)),
        "The mass of an object is impossible.",
    )?;
    need(
        object.fit.is_none_or(is_sound_choice),
        "The times of a fit are impossible.",
    )?;
    if let Some((frame, _)) = object.marks.iter().find(|(_, m)| !is_sound(m, clip)) {
        return Err(format!("The position in frame {frame} is impossible."));
    }
    if let Some((frame, _)) = object.blocks.iter().find(|(_, b)| !is_sound_block(b, clip)) {
        return Err(format!("The outline in frame {frame} is impossible."));
    }
    super::bounce::check(&object.bounces, clip.frames)?;
    let times = || object.marks.values().map(|m| m.time);
    need(
        times().zip(times().skip(1)).all(|(a, b)| a < b),
        "Its positions are not in order of time.",
    )
}

fn is_sound_choice(choice: FitChoice) -> bool {
    choice
        .between
        .is_none_or(|(from, to)| TIMES.contains(&from) && TIMES.contains(&to) && from <= to)
}

fn is_near(point: Point, clip: &Clip) -> bool {
    let within = |at: f64, side: usize| {
        let side = side as f64;
        (-OUTSIDE * side..=(1.0 + OUTSIDE) * side).contains(&at)
    };
    within(point.x, clip.width) && within(point.y, clip.height)
}

fn is_sound_block(block: &Block, clip: &Clip) -> bool {
    let across = (clip.width as f64).hypot(clip.height as f64);
    let Point { x, y } = block.half;
    block.angle.is_finite()
        && block.middle.length() <= across
        && [x, y].iter().all(|half| (0.0..=across).contains(half))
}

pub(super) fn is_sound(mark: &Mark, clip: &Clip) -> bool {
    // An uncertainty as large as the picture says nothing.
    let across = (clip.width as f64).hypot(clip.height as f64);
    let variances = 0.0..=across * across;
    let Cov2 { xx, xy, yy } = mark.cov;
    TIMES.contains(&mark.time)
        && is_near(mark.pixel, clip)
        && variances.contains(&xx)
        && variances.contains(&yy)
        // Allowing for rounding, two errors cannot share more than they have.
        && xy * xy <= xx * yy + 1e-9 * xx.max(yy).powi(2)
        && (0.0..=across).contains(&mark.radius)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_letter_is_refused_and_cleaned_text_always_passes() {
        for c in (0..=u32::from(char::MAX)).filter_map(char::from_u32) {
            assert!(!(c.is_alphanumeric() && is_unseen(c)), "{c:?}");
        }
        let messy = "a\u{1b}\n\u{202e}b".repeat(100);
        assert!(check_text(&messy, "It").is_err());
        assert_eq!(check_text(&cleaned(&messy), "It"), Ok(()));
        assert_eq!(cleaned("a\nb"), "a\u{fffd}b");
        assert_eq!(cleaned("كرة 👩\u{200d}🔬"), "كرة 👩\u{200d}🔬");
    }
}
