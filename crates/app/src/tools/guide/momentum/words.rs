//! What the guide says of a collision.

use super::model::Stage;
use tracker_core::geom::Measured;
use tracker_core::table::{Decimal, Value};

pub const MOMENTUM: &str = "kg m s⁻¹";
pub const ENERGY: &str = "J";
pub const CROWDED: &str =
    "This clip has more than two objects. The first two with points are used.";
pub const REFUSED: &str = "A mass that you typed cannot be read, so there is no result yet. Put it \
    right here.";
pub const SIGN: &str = "A minus sign means the other way along the axis. The difference is after \
    minus before.";
pub const OTHER_TOOL: &str = "The tool \"Collision\" keeps masses, objects and frames of its own, \
    so it can show other numbers for this clip.";
pub const EXACT: &str = "A mass without a ± is taken as exact, so the ± here leaves out how well \
    you weighed it.";
pub const HAND: &str = "Mark it by hand";
pub const FOLLOW: &str = "Let the program follow it";
pub const TOUCH: &str = "They touch in the frame on show";
pub const APART: &str = "Leave out one more frame on each side";
pub const FIND: &str = "Find the moment from the points";

pub fn name(stage: Stage) -> &'static str {
    match stage {
        Stage::Film => "Film it and open the clip",
        Stage::Length => "Set a known length",
        Stage::One => "Mark one object",
        Stage::Other => "Mark the other object",
        Stage::Masses => "Type both masses",
        Stage::Moment => "Find the moment of the collision",
    }
}

/// What to do at a step.
pub fn task(stage: Stage) -> &'static str {
    match stage {
        Stage::Film => "",
        Stage::Length => {
            "Drag a line along something of known length, such as a ruler on the track, and type \
             its length."
        }
        Stage::One => {
            "By hand you get a ±: click its middle in each frame that comes up, 10 or more before \
             they touch and 10 after. The program is quicker, but then the ± is not known."
        }
        Stage::Other => {
            "Do the same with the other one. Begin in the same frame, as only frames with a point \
             of both count."
        }
        Stage::Masses => "Weigh each object as it was in the clip, with everything on it.",
        Stage::Moment => {
            "Go along the video to a frame in which they touch. The arrow keys go from frame to \
             frame."
        }
    }
}

/// A value with its unit, and its ± if that is known. A line may end only before the ±.
pub fn told(value: Measured, unit: &str, is_known: bool) -> String {
    let text = if is_known {
        crate::model::told(value, unit)
    } else {
        without(value, unit)
    };
    let tied = text.replace(' ', "\u{a0}");
    tied.replace("\u{a0}±", " ±").replace("\u{a0}(±", " (±")
}

fn without(value: Measured, unit: &str) -> String {
    let value = Value::measured(value).map(Value::not_known);
    let text = value.map(|value| value.with_unit(Decimal::Point, unit));
    let text = text.unwrap_or_else(|| "not known".into());
    // Short enough for one line, as it stands beside every number.
    let text = text.replace(", uncertainty not known", " (± not known)");
    // A true minus sign, as in all other numbers.
    match text.strip_prefix('-') {
        Some(rest) => format!("−{rest}"),
        None => text.replacen("(-", "(−", 1),
    }
}

/// A difference without what is left of rounding inside the computer, which would look like
/// a tiny number that was measured.
pub fn difference(value: Measured, of: [Measured; 2]) -> Measured {
    let largest = of.map(|part| part.value.abs());
    let is_noise = value.value.abs() < 1e-9 * largest[0].max(largest[1]);
    Measured::new(if is_noise { 0.0 } else { value.value }, value.sigma)
}

/// Without a sign.
pub fn size(value: Measured) -> Measured {
    Measured::new(value.value.abs(), value.sigma)
}
