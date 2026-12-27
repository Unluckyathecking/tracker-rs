//! What the model tool saves, and how that is changed.

use crate::model::{Session, Step, Unit};
use serde::{Deserialize, Serialize};
use tracker_core::analysis::{Quantity, Row};
use tracker_core::geom::Point;
use tracker_core::predict::{Given, Law, Model, READY, Ready, Start, Wrong};

pub const KEY: &str = "predict";

const LABEL: &str = "model";

/// More objects than the window shows.
const MOST: usize = 100;

/// In characters. Enough for anything that fits on one line of a book.
pub const LONGEST_FORMULA: usize = 200;

/// The project's own unit, which another program may have made long.
const LONGEST_LENGTHS_IN: usize = 100;

/// Larger than anything on film in millimetres.
const SIZES: std::ops::RangeInclusive<f64> = -1e15..=1e15;

/// Usually the free-fall acceleration, whoever writes the formula.
const GRAVITY: &str = "g";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Number {
    pub name: String,
    pub value: f64,
}

/// The model of one object.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Made {
    /// The number of the object, which stays its own when others are removed.
    pub object: u32,
    /// The unit of length that the numbers are in.
    pub lengths_in: String,
    pub law: Law,
    /// Along x and along y.
    pub formulas: [String; 2],
    pub numbers: Vec<Number>,
    pub start: Start,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Models {
    pub all: Vec<Made>,
}

impl Made {
    /// Whether the formula is one is found only when it is worked out.
    fn makes_sense(&self) -> bool {
        let is_short = |text: &String| text.chars().nth(LONGEST_FORMULA).is_none();
        let numbers = self.numbers.iter().map(|number| number.value);
        self.formulas.iter().all(is_short)
            && self.lengths_in.chars().nth(LONGEST_LENGTHS_IN).is_none()
            && self.numbers.len() <= tracker_core::predict::MOST_NUMBERS
            && numbers.chain(self.start.values()).all(is_right)
    }

    pub fn texts(&self) -> [&str; 2] {
        self.formulas.each_ref().map(String::as_str)
    }

    pub fn parse(&self) -> Result<Model, Wrong> {
        Model::parse(self.law, self.texts())
    }

    /// The ready-made one that it still is, whatever its numbers.
    pub fn ready(&self) -> Option<&'static Ready> {
        Ready::with(self.law, self.texts())
    }

    pub fn value(&self, name: &str) -> Option<f64> {
        let number = self.numbers.iter().find(|number| number.name == name)?;
        Some(number.value)
    }

    /// The same number for formulas of another kind. Only `g` is in another unit there.
    fn number(&self, name: &str, law: Law, metres: f64) -> Option<f64> {
        let value = self.value(name)?;
        if name != GRAVITY || law == self.law {
            return Some(value);
        }
        Some(value * (per_metre(law, metres) / per_metre(self.law, metres)))
    }

    /// Take these formulas, and keep the numbers that are still in them.
    fn say(&mut self, law: Law, formulas: [&str; 2], metres: f64) -> Result<(), Wrong> {
        let model = Model::parse(law, formulas)?;
        let numbers = model.numbers().iter().map(|name| Number {
            name: name.clone(),
            value: self
                .number(name, law, metres)
                .unwrap_or_else(|| first(name, law, metres)),
        });
        self.numbers = numbers.collect();
        self.law = law;
        self.formulas = formulas.map(str::to_owned);
        Ok(())
    }
}

pub fn is_right(value: f64) -> bool {
    SIZES.contains(&value)
}

/// What a new number begins with.
fn first(name: &str, law: Law, metres: f64) -> f64 {
    match name {
        GRAVITY => 9.81 * per_metre(law, metres),
        _ => 1.0,
    }
}

/// How many units of length `g` counts for each metre. In a force it has to be in newtons
/// for each kilogram, or `m*g` would not be in newtons.
fn per_metre(law: Law, metres: f64) -> f64 {
    match law {
        Law::Force => 1.0,
        Law::Place | Law::Acceleration => 1.0 / metres,
    }
}

impl Models {
    pub fn of(session: &Session) -> Result<Self, String> {
        let models: Self = session.part(KEY)?;
        let mut objects: Vec<u32> = models.all.iter().map(|made| made.object).collect();
        objects.sort_unstable();
        objects.dedup();
        let is_right = models.all.len() <= MOST
            && objects.len() == models.all.len()
            && models.all.iter().all(Made::makes_sense);
        if is_right {
            Ok(models)
        } else {
            Err("The models in this project make no sense, so none is shown.".into())
        }
    }
}

/// The model of the chosen object.
pub fn made(session: &Session) -> Option<Made> {
    let object = session.chosen_object().number;
    let models = Models::of(session).ok()?;
    models.all.into_iter().find(|made| made.object == object)
}

/// Metres in the project's unit of length, or why there can be no model.
pub fn metres(session: &Session) -> Result<f64, String> {
    let calibration = &session.project().calibration;
    if calibration.scale.is_none() {
        return Err(
            "A model needs real lengths. Set a known length first, at the Length step.".into(),
        );
    }
    let unit = Unit::from_symbol(&calibration.unit);
    unit.and_then(|unit| unit.turn(1.0, Unit::Metres))
        .ok_or_else(|| {
            "A model needs lengths in m, cm or mm. Set the length again in one of these.".into()
        })
}

pub fn why_not(session: &Session) -> Option<String> {
    if session.step() != Step::Graph {
        return Some("Go to the graph first.".into());
    }
    let can = Models::of(session).and_then(|_| metres(session));
    can.err()
}

/// Why the numbers of a model mean something else now.
pub fn other_unit(session: &Session, made: &Made) -> Option<String> {
    let now = session.project().calibration.unit();
    (made.lengths_in != now).then(|| {
        format!(
            "This model has lengths in {}, and the project now has {now}. Set the unit back, or \
             remove the model and begin again.",
            made.lengths_in
        )
    })
}

/// Change the model of the chosen object. Nothing instead of one takes it away.
fn change(
    session: &mut Session,
    made: Option<Made>,
    save: fn(&mut Session, &Models) -> Result<(), String>,
) -> Result<(), String> {
    let mut models = Models::of(session)?;
    let object = session.chosen_object().number;
    let place = models.all.iter().position(|made| made.object == object);
    match (place, made) {
        (Some(k), Some(made)) => models.all[k] = made,
        (Some(k), None) => {
            models.all.remove(k);
        }
        (None, Some(made)) if models.all.len() < MOST => models.all.push(made),
        (None, Some(_)) => return Err(format!("There can be at most {MOST} models.")),
        (None, None) => return Ok(()),
    }
    if models.all.iter().all(Made::makes_sense) {
        save(session, &models)
    } else {
        Err("That number is too large.".into())
    }
}

fn set(session: &mut Session, made: Option<Made>) -> Result<(), String> {
    change(session, made, |session, models| {
        session.set_part(KEY, LABEL, models)
    })
}

/// While a number is dragged.
pub fn adjust(session: &mut Session, made: Made) -> Result<(), String> {
    change(session, Some(made), |session, models| {
        session.adjust_part(KEY, LABEL, models)
    })
}

pub fn remove(session: &mut Session) -> Result<(), String> {
    set(session, None)
}

/// Where and how fast a point is.
pub fn start_at(row: &Row) -> Option<Start> {
    let velocity = row.state.velocity?;
    let place = row.state.position;
    Some(Start {
        time: row.state.time,
        place: Point::new(place.x.value, place.y.value),
        velocity: Point::new(velocity.x.value, velocity.y.value),
    })
}

/// The start at the point of this frame, or at the first that has a speed.
pub fn start_from(session: &Session, frame: Option<usize>) -> Result<Start, String> {
    let rows = &session.analysis().rows;
    let Some(frame) = frame else {
        let why = "There is no speed to start with. It takes three points or more.";
        return rows.iter().find_map(start_at).ok_or_else(|| why.into());
    };
    let row = rows.iter().find(|row| row.frame == frame);
    let row = row.ok_or("There is no point in this frame. Move along the video to one.")?;
    start_at(row).ok_or_else(|| "There is no speed at this point. Choose another one.".into())
}

pub fn set_start(session: &mut Session, frame: Option<usize>) -> Result<(), String> {
    let Some(made) = made(session) else {
        return Ok(());
    };
    let start = start_from(session, frame)?;
    set(session, Some(Made { start, ..made }))
}

/// The corners of the box round all points.
pub fn corners(rows: &[Row]) -> Option<(Point, Point)> {
    let places = rows.iter().map(|row| row.state.position);
    let places = places.map(|at| Point::new(at.x.value, at.y.value));
    let first = places.clone().next()?;
    Some(places.fold((first, first), |(low, high), at| {
        (
            Point::new(low.x.min(at.x), low.y.min(at.y)),
            Point::new(high.x.max(at.x), high.y.max(at.y)),
        )
    }))
}

/// Begin with a ready-made model, or put it in the place of the one there is. That keeps
/// its start, g and mass.
pub fn choose(session: &mut Session, ready: &Ready) -> Result<(), String> {
    let metres = metres(session)?;
    // Its numbers would mean something else in another unit.
    let old = made(session).filter(|made| other_unit(session, made).is_none());
    let start = match &old {
        Some(old) => old.start,
        None => start_from(session, None)?,
    };
    let (low, high) = corners(&session.analysis().rows).ok_or("There are no points yet.")?;
    let given = Given {
        metres,
        start,
        low,
        high,
    };
    let kept = |name: &str| {
        let is_kept = [GRAVITY, tracker_core::predict::MASS].contains(&name);
        old.as_ref()
            .filter(|_| is_kept)?
            .number(name, ready.law, metres)
    };
    let numbers = ready.numbers.iter().map(|about| Number {
        name: about.name.into(),
        value: kept(about.name)
            .or_else(|| ready.first(about.name, &given))
            .unwrap_or(1.0),
    });
    let made = Made {
        object: session.chosen_object().number,
        lengths_in: session.project().calibration.unit().into(),
        law: ready.law,
        formulas: ready.formulas.map(str::to_owned),
        numbers: numbers.collect(),
        start,
    };
    set(session, Some(made))
}

/// The same throw to begin with, in formulas for something else.
pub fn give(session: &mut Session, law: Law) -> Result<(), String> {
    let formulas = match law {
        Law::Place => READY[2].formulas,
        Law::Acceleration => ["0", "-g"],
        Law::Force => ["0", "-m*g"],
    };
    write(session, law, formulas).map_err(|wrong| wrong.why)
}

/// Take these formulas for the chosen object.
pub fn write(session: &mut Session, law: Law, formulas: [&str; 2]) -> Result<(), Wrong> {
    let told = |why: String| Wrong {
        formula: 0,
        at: None,
        why,
    };
    let metres = metres(session).map_err(told)?;
    let Some(mut made) = made(session) else {
        return Ok(());
    };
    let formulas = formulas.map(str::trim_end);
    let is_long = |text: &str| text.chars().nth(LONGEST_FORMULA).is_some();
    if let Some(formula) = formulas.iter().position(|text| is_long(text)) {
        return Err(Wrong {
            formula,
            at: Some(LONGEST_FORMULA),
            why: format!("A formula can be at most {LONGEST_FORMULA} characters long here."),
        });
    }
    made.say(law, formulas, metres)?;
    set(session, Some(made)).map_err(told)
}

/// With the errors that points share, as a person reads them off the graph.
pub fn place_of(session: &Session, row: &Row) -> Option<[tracker_core::geom::Measured; 2]> {
    let analysis = session.analysis();
    let [x, y] = [Quantity::X, Quantity::Y].map(|quantity| analysis.value(row, quantity));
    Some([x?, y?])
}
