//! What the arrows tool says.

use super::model::Kind;
use super::work::{Arrow, Drawn};
use crate::model::{Session, told, told_angle};
use tracker_core::geom::Measured;
use tracker_core::notation::{self, written};

const IN_RADIANS: &str = "Directions go anticlockwise from the x axis: 0 is along x, and a quarter \
    of a turn, π/2 rad, is along y.";

const DIRECTIONS: &str = "Directions go anticlockwise from the x axis: 0° is along x, and 90° \
    is along y.";

const FORCE: &str = "The net force is mass times acceleration. That is all the forces on the \
    object added together, with its weight.";

const NOT_COVERED: &str = "± does not cover a wrong known length, or an object that moves towards \
    the camera or away from it. Right after a throw or a bounce, and right before one, speeds \
    and accelerations can be further out than ± says.";

const NOT_COVERED_WITHOUT_LENGTH: &str = "± does not cover an object that moves towards the \
    camera or away from it. Right after a throw or a bounce, and right before one, speeds and \
    accelerations can be further out than ± says.";

pub const HERE_UNCHECKED: &str = "This place has not been checked. If it is wrong, so is this.";

/// The size, and the direction if it is known.
pub fn reading(arrow: &Arrow, length: &str) -> String {
    let kind = arrow.kind;
    let size = told(arrow.found.size, &tidy(kind, length));
    let size = tied(&format!("{} = {size}", kind.letter()));
    match arrow.found.direction {
        Some(angle) => format!("{size}, direction {}", tied(&told_angle(angle))),
        None => size,
    }
}

/// A number, its ± and its unit stay on one line.
fn tied(text: &str) -> String {
    text.replace(' ', "\u{a0}")
}

fn tidy(kind: Kind, length: &str) -> String {
    crate::model::tidy_unit(&kind.unit(length))
}

/// Why there is no arrow, or not all of it.
pub fn remark(arrow: &Arrow, picture: (usize, usize)) -> Option<&'static str> {
    match arrow.drawn {
        Drawn::Unknown if arrow.shows_edge(picture) => Some(
            "Its ± is too large to tell which way it points, so there is no arrow. The dashed \
             line goes round where it could end.",
        ),
        Drawn::Unknown => {
            Some("Its ± is too large to tell which way it points, so there is no arrow.")
        }
        Drawn::TooLong => Some(
            "There is no arrow, as it would end where this picture shows no part of what is \
             measured. Make it shorter.",
        ),
        Drawn::Arrow(_) if arrow.is_short() => {
            Some("The arrow is too short to see. Make it longer.")
        }
        Drawn::Arrow(_) if arrow.leaves(picture) => {
            Some("The arrow goes out of the picture. Make it shorter to see all of it.")
        }
        Drawn::Arrow(_) => None,
    }
}

/// What a ruler on the picture would need to know.
pub fn length(kind: Kind, length: f64, unit: &str) -> String {
    let stands_in = if kind.needs_mass() { "m" } else { unit };
    let long = told(Measured::new(length, 0.0), stands_in);
    let turn = notation::now().units.turn(&tidy(kind, unit));
    let one = written(&format!("{} {}", turn.value(1.0), turn.unit));
    format!("Drawn {} long for {}.", tied(&long), tied(&one))
}

/// How many of the frames before this one have no arrow of a kind, as nobody could tell
/// which way it points.
pub fn left_out(kind: Kind, count: usize) -> Option<String> {
    let frames = match count {
        0 => return None,
        1 => "1 earlier frame".to_owned(),
        n => format!("{n} earlier frames"),
    };
    let name = kind.name().to_lowercase();
    Some(format!(
        "No {name} arrow in {frames}, where it cannot be drawn or its direction is not known."
    ))
}

/// What the numbers mean and what their ± leaves out.
pub fn about(session: &Session, has_force: bool) -> Vec<&'static str> {
    let in_radians = !notation::now().units.turn("°").is_none();
    let mut said = vec![if in_radians { IN_RADIANS } else { DIRECTIONS }];
    if has_force {
        said.push(FORCE);
    }
    said.push(if session.project().calibration.scale.is_some() {
        NOT_COVERED
    } else {
        NOT_COVERED_WITHOUT_LENGTH
    });
    said
}
