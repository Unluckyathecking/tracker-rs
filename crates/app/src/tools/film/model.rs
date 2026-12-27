//! What goes into the video that is saved.

use crate::model::{Listed, Session};
use std::num::NonZeroUsize;
use tracker_core::film::{Film, Shape, Track};
use tracker_core::project::ClipRange;

pub const KEY: &str = "film";

/// What the user has chosen. It is for one video only, so no project keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choices {
    /// Also what is outside the part in use.
    pub whole: bool,
    pub axes: bool,
    pub words: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            whole: false,
            axes: true,
            words: true,
        }
    }
}

/// Colours as red, green and blue.
pub type Rgb = [u8; 3];

/// Why there is nothing to save yet.
pub fn why_not(session: &Session) -> Option<String> {
    let has_track = session.marks().any(|(_, marks)| !marks.is_empty());
    let is_empty = !has_track && session.drawings().is_empty();
    is_empty.then(|| "There is no track yet. Follow or mark an object first.".into())
}

/// The part in use, or everything if there is none.
fn range(session: &Session, whole: bool) -> ClipRange {
    let part = session.project().range.filter(|_| !whole);
    part.unwrap_or(ClipRange {
        start: 0,
        end: session.clip.last(),
        step: NonZeroUsize::MIN,
    })
}

/// The part in use in words, if it is not the whole clip.
pub fn part(session: &Session) -> Option<String> {
    let ClipRange { start, end, step } = session.project().range?;
    let every = match step.get() {
        1 => String::new(),
        step => format!(", 1 in {step}"),
    };
    Some(format!(
        "Only the part in use (frames {start} to {end}{every})"
    ))
}

/// The objects that the video shows now, as it shows them.
pub fn film(
    session: &Session,
    choices: Choices,
    colour_of: impl Fn(usize) -> Rgb,
    ring: Rgb,
) -> Film {
    let tracks = session.marks().filter(|(_, marks)| !marks.is_empty());
    let tracks = tracks.map(|(object, _)| Track {
        object: object.place,
        name: object.name.clone(),
        colour: colour_of(object.look),
        shape: shape(object.look),
        trail: session.trail_wanted(object),
    });
    Film {
        project: session.project().clone(),
        range: range(session, choices.whole),
        tracks: tracks.collect(),
        ring,
        axes: choices.axes,
        words: choices.words,
        drawings: session.drawings().to_vec(),
    }
}

/// The shape on the video and the graph, in the order of `ui/looks.rs`.
fn shape(look: usize) -> Shape {
    match look {
        0 => Shape::Circle,
        1 => Shape::Diamond,
        2 => Shape::Up,
        3 => Shape::Down,
        4 => Shape::Cross,
        _ => Shape::Plus,
    }
}

/// A reminder of the places that nobody has checked yet.
pub fn to_check(session: &Session) -> Option<String> {
    let project = session.project();
    let counts = session
        .marks()
        .map(|(object, _)| project.to_check(object.place).len());
    let is_cut = |(object, _): (&Listed, _)| session.trail_wanted(object).is_some();
    let sign = if session.marks().any(is_cut) {
        "Those that the video shows get hollow triangles."
    } else {
        "They get hollow triangles."
    };
    match counts.sum::<usize>() {
        0 => None,
        1 => Some("1 place is still to be checked. It gets a hollow triangle.".into()),
        n => Some(format!("{n} places are still to be checked. {sign}")),
    }
}

/// A name to begin with, from that of the clip.
pub fn file_name(session: &Session) -> String {
    let name = &session.clip.name;
    let stem = name.rsplit_once('.').map_or(&name[..], |(stem, _)| stem);
    format!("{stem} with track.mp4")
}
