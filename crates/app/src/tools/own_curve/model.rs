//! What the tool for typed curves saves, and how that is changed.

use crate::model::{Graph, Session, Step, quantity};
use serde::{Deserialize, Serialize};
use tracker_core::analysis::Quantity;
use tracker_core::custom::{Curve, CustomError, MAX_PARAMETERS};

pub const KEY: &str = "own_curve";

const LABEL: &str = "your own curve";

/// More than all objects that the window shows, with a few graphs of each.
const MOST: usize = 300;

/// In characters. Enough for anything that fits on one line of a book.
pub const LONGEST: usize = 200;

/// The project's own unit, which another program may have made long.
const LONGEST_LENGTHS_IN: usize = 100;

/// Larger than anything on film in millimetres.
const SIZES: std::ops::RangeInclusive<f64> = -1e15..=1e15;

/// Which graph a curve is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Of {
    X,
    Y,
    Vx,
    Vy,
    Speed,
    Ax,
    Ay,
    Acceleration,
}

/// What somebody said of one number in an equation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Constant {
    pub name: String,
    pub value: f64,
    /// Whether it keeps this value. If not, the search for the best one starts here.
    pub is_held: bool,
}

/// From the point in one frame to that in another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub first: usize,
    pub last: usize,
}

/// The curve for one graph of one object.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Typed {
    /// The number of the object, which stays its own when others are removed.
    pub object: u32,
    pub of: Of,
    /// What stands after the equals sign.
    pub equation: String,
    /// Only those that somebody said something of.
    pub constants: Vec<Constant>,
    /// The unit of length that these were typed in.
    pub lengths_in: String,
    /// The points that it is fitted to, or else all of them.
    pub part: Option<Part>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Curves {
    pub all: Vec<Typed>,
}

impl From<Quantity> for Of {
    fn from(quantity: Quantity) -> Self {
        match quantity {
            Quantity::X => Self::X,
            Quantity::Y => Self::Y,
            Quantity::Vx => Self::Vx,
            Quantity::Vy => Self::Vy,
            Quantity::Speed => Self::Speed,
            Quantity::Ax => Self::Ax,
            Quantity::Ay => Self::Ay,
            Quantity::Acceleration => Self::Acceleration,
        }
    }
}

impl Part {
    /// Between two frames, in either order.
    pub fn between(a: usize, b: usize) -> Self {
        Self {
            first: a.min(b),
            last: a.max(b),
        }
    }

    pub fn whole(graph: &Graph) -> Option<Self> {
        let (first, last) = (graph.dots.first()?, graph.dots.last()?);
        Some(Self::between(first.frame, last.frame))
    }

    /// As much of it as the graph has points for.
    pub fn on(self, graph: &Graph) -> Option<Self> {
        let is_in = |frame: usize| (self.first..=self.last).contains(&frame);
        let mut frames = graph.dots.iter().map(|dot| dot.frame);
        let first = frames.clone().find(|frame| is_in(*frame))?;
        let last = frames.rfind(|frame| is_in(*frame))?;
        Some(Self { first, last })
    }
}

impl Typed {
    /// Whether the equation is one is found only when it is read.
    fn makes_sense(&self) -> bool {
        let is_short = |text: &String, most: usize| text.chars().nth(most).is_none();
        let mut names: Vec<&str> = self.constants.iter().map(|c| c.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        is_short(&self.equation, LONGEST)
            && is_short(&self.lengths_in, LONGEST_LENGTHS_IN)
            && self.constants.len() <= MAX_PARAMETERS
            && names.len() == self.constants.len()
            && self
                .constants
                .iter()
                .all(|constant| is_short(&constant.name, LONGEST) && is_right(constant.value))
            && self.part.is_none_or(|part| part.first <= part.last)
    }

    pub fn constant(&self, name: &str) -> Option<&Constant> {
        self.constants.iter().find(|constant| constant.name == name)
    }

    /// Whether the numbers typed are in another unit than the project has now.
    pub fn is_stale(&self, session: &Session) -> bool {
        !self.constants.is_empty() && self.lengths_in != lengths_in(session)
    }
}

pub fn is_right(value: f64) -> bool {
    SIZES.contains(&value)
}

/// Why an equation cannot be used, and at which character.
#[derive(Clone, Debug, PartialEq)]
pub struct Wrong {
    pub at: Option<usize>,
    pub why: String,
}

impl From<CustomError> for Wrong {
    fn from(error: CustomError) -> Self {
        let at = match &error {
            CustomError::Formula(error) => Some(error.at),
            _ => None,
        };
        Self {
            at,
            why: error.to_string(),
        }
    }
}

pub fn parse(equation: &str) -> Result<Curve, Wrong> {
    Ok(Curve::parse(equation, "t")?)
}

impl Curves {
    pub fn of(session: &Session) -> Result<Self, String> {
        let curves: Self = session.part(KEY)?;
        let is_first = |(k, one): (usize, &Typed)| {
            let mut before = curves.all[..k].iter();
            !before.any(|other| (other.object, other.of) == (one.object, one.of))
        };
        let is_right = curves.all.len() <= MOST
            && curves.all.iter().all(Typed::makes_sense)
            && curves.all.iter().enumerate().all(is_first);
        if is_right {
            Ok(curves)
        } else {
            Err("The typed curves in this project make no sense, so none is shown.".into())
        }
    }
}

pub fn why_not(session: &Session) -> Option<String> {
    if session.step() != Step::Graph {
        return Some("Go to the graph first.".into());
    }
    Curves::of(session).err()
}

/// What the graph on show is of.
pub fn shown(session: &Session) -> Quantity {
    quantity(session.kind(), session.way())
}

fn lengths_in(session: &Session) -> String {
    session.analysis().unit.clone()
}

/// The curve typed for the graph on show.
pub fn typed(session: &Session) -> Option<Typed> {
    let (object, of) = (session.chosen_object().number, shown(session).into());
    let curves = Curves::of(session).ok()?.all;
    let mut curves = curves.into_iter();
    curves.find(|one| (one.object, one.of) == (object, of))
}

/// Put this in the place of the curve for the graph on show, as one step to undo.
fn set(session: &mut Session, typed: Option<Typed>) -> Result<(), String> {
    let mut curves = Curves::of(session)?;
    let (object, of) = (session.chosen_object().number, shown(session).into());
    let is_it = |one: &Typed| (one.object, one.of) == (object, of);
    match (curves.all.iter().position(is_it), typed) {
        (Some(k), Some(typed)) => curves.all[k] = typed,
        (Some(k), None) => {
            curves.all.remove(k);
        }
        (None, Some(typed)) if curves.all.len() < MOST => curves.all.push(typed),
        (None, Some(_)) => return Err(format!("There can be at most {MOST} typed curves.")),
        (None, None) => return Ok(()),
    }
    if !curves.all.iter().all(Typed::makes_sense) {
        return Err("That number is too large.".into());
    }
    session.set_part(KEY, LABEL, &curves)
}

pub fn remove(session: &mut Session) -> Result<(), String> {
    set(session, None)
}

/// Take this equation, and keep what was said of the numbers that are still in it. `part`
/// is what was chosen before there was one.
pub fn write(session: &mut Session, equation: &str, part: Option<Part>) -> Result<(), Wrong> {
    let equation = equation.trim();
    if equation.chars().nth(LONGEST).is_some() {
        return Err(Wrong {
            at: Some(LONGEST),
            why: format!("An equation can have at most {LONGEST} characters."),
        });
    }
    let curve = parse(equation)?;
    let old = typed(session);
    let mut new = old.unwrap_or_else(|| Typed {
        object: session.chosen_object().number,
        of: shown(session).into(),
        equation: String::new(),
        constants: Vec::new(),
        lengths_in: lengths_in(session),
        part,
    });
    new.equation = equation.to_owned();
    new.constants
        .retain(|constant| curve.parameters.contains(&constant.name));
    set(session, Some(new)).map_err(|why| Wrong { at: None, why })
}

/// Say something of one number, or nothing any more.
pub fn say(session: &mut Session, name: &str, said: Option<(f64, bool)>) -> Result<(), String> {
    let Some(mut typed) = typed(session) else {
        return Ok(());
    };
    if typed.constants.is_empty() {
        typed.lengths_in = lengths_in(session);
    }
    let place = typed.constants.iter().position(|c| c.name == name);
    match (place, said) {
        (Some(k), Some((value, is_held))) => {
            typed.constants[k].value = value;
            typed.constants[k].is_held = is_held;
        }
        (Some(k), None) => {
            typed.constants.remove(k);
        }
        (None, Some((value, is_held))) => typed.constants.push(Constant {
            name: name.to_owned(),
            value,
            is_held,
        }),
        (None, None) => {}
    }
    set(session, Some(typed))
}

/// The user says that the numbers are right in the unit that lengths have now.
pub fn keep_numbers(session: &mut Session) -> Result<(), String> {
    let Some(mut typed) = typed(session) else {
        return Ok(());
    };
    typed.lengths_in = lengths_in(session);
    set(session, Some(typed))
}

pub fn choose(session: &mut Session, part: Option<Part>) -> Result<(), String> {
    let Some(typed) = typed(session) else {
        return Ok(());
    };
    set(session, Some(Typed { part, ..typed }))
}
