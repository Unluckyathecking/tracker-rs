//! What the tool for relative motion says about its numbers, and its columns.

use super::model::{Settings, listed};
use super::work::Work;
use crate::model::{Session, tidy_unit, told};
use tracker_core::analysis::{Apart, Quantity, Relative};
use tracker_core::notation::seconds;
use tracker_core::table::{Column, Tilt, Value};

pub const GONE: &str = "The object to measure from is gone. Choose another.";

pub const CAMERA: &str = "Did the camera shake or move a little? Follow something in the \
    background that stands still as well, such as a mark on the wall, and measure from it. That \
    takes the camera's movement out.";

pub const ADD: &str = "There is only one object so far. Close this tool, press \"Add another \
    object\" and follow what you want to measure from.";

pub fn stands_still(name: &str) -> String {
    let name = short(name);
    format!("{name} stands still, and the camera moves")
}

/// What following something at rest can put right, and what it cannot.
pub const LIMITS: &str = "This takes out shifts of the picture: sideways, up and down. It does \
    not put right a camera that turned, was tilted to one side or zoomed. The thing at rest has \
    to be as far from the camera as the motion, or the shift taken out is too large or too \
    small. Both ends of the known length have to be marked in the same frame.";

const AXES: &str = "x and y are the directions of the axes. Where the axes start makes no \
    difference here.";

/// Letters of a name that fit in a sentence.
const SHORT: usize = 24;

/// The six that are shown.
pub const ALL: [Quantity; 6] = [
    Quantity::X,
    Quantity::Y,
    Quantity::Vx,
    Quantity::Vy,
    Quantity::Ax,
    Quantity::Ay,
];

pub fn short(name: &str) -> String {
    if name.chars().count() <= SHORT {
        return name.into();
    }
    let start: String = name.chars().take(SHORT - 1).collect();
    format!("{}…", start.trim_end())
}

pub fn from_itself(name: &str) -> String {
    let name = short(name);
    format!("You measure from {name}, so choose another object to look at.")
}

pub fn without_points(name: &str) -> String {
    let name = short(name);
    format!("{name} has no points yet. Close this tool and follow it first.")
}

pub fn never_together(object: &str, other: &str) -> String {
    let (object, other) = (short(object), short(other));
    format!("No frame has a point of both {object} and {other}, so nothing can be compared.")
}

/// Why the movement of the camera cannot be taken out, if it cannot.
pub fn no_camera(tilt: Tilt) -> Option<&'static str> {
    match tilt {
        Tilt::NotCorrected | Tilt::Steadied { .. } => None,
        Tilt::Corrected => Some(
            "The camera is corrected with a rectangle that was marked in one frame. Once the \
             camera moves, it no longer fits, so the movement cannot be taken out. Use a known \
             length instead, or take the tick away if the camera stood still.",
        ),
        Tilt::AlongRuler => Some(
            "The camera is corrected with marks along a ruler in one frame. Once the camera \
             moves, they no longer fit, so the movement cannot be taken out. Use a known length \
             with two ends, or take the tick away if the camera stood still.",
        ),
    }
}

/// Why there is nothing in a frame.
pub fn missing(session: &Session, name: &str, place: usize, frame: usize) -> String {
    let name = short(name);
    let marks = &session.project().objects[place].marks;
    if marks.contains_key(&frame) {
        format!("The point of {name} in this frame is not used, so there is no value.")
    } else {
        format!("{name} has no point in this frame, so there is no value.")
    }
}

/// What to know before trusting the numbers.
pub fn notes(found: &Relative, rows: &[Option<Apart>], from: &str) -> Vec<String> {
    /// More frames than this from place to place leave time for a lot to happen.
    const MANY: usize = 3;
    let from = short(from);
    let mut said = Vec::new();
    let missing = rows.iter().filter(|row| row.is_none()).count();
    if missing > 0 {
        let points = if missing == 1 {
            "point has"
        } else {
            "points have"
        };
        said.push(format!(
            "{missing} {points} no value, because {from} has no usable point there."
        ));
    }
    if found.longest_step > MANY {
        said.push(format!(
            "Some places are {} frames apart, which is {}. Velocity and acceleration do not \
             show what happened between them.",
            found.longest_step,
            seconds(found.longest_time, 2)
        ));
    }
    if found.assumed > 0 {
        let (points, them) = match found.assumed {
            1 => ("1 point".into(), "it"),
            many => (format!("{many} points"), "them"),
        };
        said.push(format!(
            "The ± of {points} takes the usual error of a click or of following, as there are \
             too few like {them} to judge."
        ));
    }
    match rows.iter().flatten().filter(|row| row.to_check).count() {
        0 => {}
        1 => said.push("1 place used here has not been checked, so it may be wrong.".into()),
        many => said.push(format!(
            "{many} places used here have not been checked, so they may be wrong."
        )),
    }
    let is_without = |row: &Apart| row.state.velocity.is_none();
    if rows.iter().flatten().any(is_without) {
        said.push(
            "Velocity and acceleration take three places close together, with no new click \
             and no marked bounce between them. Some points have none."
                .into(),
        );
    }
    said
}

/// As in "Position x", for a line of its own.
pub fn name(quantity: Quantity) -> &'static str {
    match quantity {
        Quantity::X => "Position x",
        Quantity::Y => "Position y",
        Quantity::Vx => "Velocity x",
        Quantity::Vy => "Velocity y",
        Quantity::Ax => "Acceleration x",
        Quantity::Ay => "Acceleration y",
        other => other.name(),
    }
}

/// With its unit as it is printed.
pub fn unit(session: &Session, quantity: Quantity) -> String {
    tidy_unit(&quantity.unit(session.project().calibration.unit()))
}

pub fn value(session: &Session, at: &Apart, quantity: Quantity) -> String {
    let value = quantity.of(&at.state);
    value.map_or("not known here".into(), |value| {
        told(value, &unit(session, quantity))
    })
}

/// What the numbers mean and what ± leaves out.
pub fn about(session: &Session, settings: Settings) -> Vec<String> {
    let mut said = vec![AXES.to_owned()];
    if settings.is_fixed {
        said.push(LIMITS.to_owned());
    }
    said.push(
        "± allows for small errors in the places of both objects, for the way that followed \
         places are off together, and for the scale. It does not cover objects at different \
         distances from the camera. Beside a throw, or a bounce that is not marked, \
         velocity and acceleration can be further out than ± says."
            .into(),
    );
    let more = &session.analysis().not_covered;
    if !more.is_empty() {
        said.push(more.clone());
    }
    said
}

/// One entry for each point of the chosen object.
pub fn columns(session: &Session, settings: Settings, work: &Work) -> Vec<Column> {
    let from = settings.from.and_then(|number| listed(session, number));
    let Some(from) = from else {
        return Vec::new();
    };
    let what = if settings.is_fixed {
        "which stands still, so the movement of the camera is taken out"
    } else {
        "as seen from it"
    };
    let start = format!("Relative motion: measured from {}, {what}.", from.name);
    let mut said = vec![start];
    said.extend(about(session, settings));
    said.extend(work.notes.iter().cloned());
    let note = said.join(" ");
    let column = |quantity: Quantity| {
        let values = work.rows.iter().map(|at| {
            let at = at.as_ref()?;
            Value::measured(quantity.of(&at.state)?)
        });
        let symbol = format!("{} rel", quantity.symbol());
        let name = format!("Relative {}", quantity.name().to_lowercase());
        let unit = quantity.unit(session.project().calibration.unit());
        Column::numbers(&name, &symbol, &unit, values).with_note(&note)
    };
    let mut columns: Vec<Column> = ALL.map(column).into();
    if work.rows.iter().flatten().any(|at| at.to_check) {
        let is_to_check = |at: &Option<Apart>| at.is_some_and(|at| at.to_check);
        let words = work.rows.iter();
        let words = words.map(|at| if is_to_check(at) { "yes" } else { "" });
        columns.push(Column::text("Relative motion to check", words).with_note(&note));
    }
    columns
}
