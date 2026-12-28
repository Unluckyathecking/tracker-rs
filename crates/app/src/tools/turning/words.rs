//! What the turning tool says about its numbers, and its columns.

use super::model::{About, Settings, Unit};
use super::work::{At, Round, Why, Work};
use crate::model::{Session, told, told_angle};
use tracker_core::geom::Measured;
use tracker_core::table::{Column, Tilt, Value};

pub const START: &str = "The axes have not been moved, so their origin is where the first object \
    started. An object seldom turns about that. Move the axes, or click the point on the video.";

const AVERAGE: &str = "They did not all take as long, so these are averages.";

const ONE: &str = "One turn does not show whether the next takes as long.";

const COUNTS: &str = "Angles count anticlockwise from the x axis and go on past a whole turn.";

pub fn why(why: Why) -> &'static str {
    match why {
        Why::TooClose => "The object is too close to the point here, so its angle is not known.",
        Why::NoCentre => {
            "The object to turn about was not found in this frame, so there is no angle."
        }
        Why::TooFew => "There are too few points to give an angle. It takes three points or more.",
    }
}

/// The three quantities, as they are named everywhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quantity {
    #[default]
    Angle,
    Velocity,
    Acceleration,
}

impl Quantity {
    pub const ALL: [Self; 3] = [Self::Angle, Self::Velocity, Self::Acceleration];

    pub fn name(self) -> &'static str {
        match self {
            Self::Angle => "Angle about the point",
            Self::Velocity => "Angular velocity",
            Self::Acceleration => "Angular acceleration",
        }
    }

    /// A formula uses a column by its name. If this were the same for both units, a change of
    /// the unit would make the formula's numbers 57 times too large without a word.
    pub fn column(self, unit: Unit) -> String {
        match unit {
            Unit::Degrees => format!("{} in degrees", self.name()),
            Unit::Radians => self.name().into(),
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Angle => "θ",
            Self::Velocity => "ω",
            Self::Acceleration => "α",
        }
    }

    pub fn unit(self, unit: Unit) -> String {
        let per = match self {
            Self::Angle => "",
            Self::Velocity => " s⁻¹",
            Self::Acceleration => " s⁻²",
        };
        format!("{}{per}", unit.symbol())
    }

    pub fn of(self, at: &At, unit: Unit) -> Option<Measured> {
        let value = match self {
            Self::Angle => Some(at.angle),
            Self::Velocity => at.velocity,
            Self::Acceleration => at.acceleration,
        };
        value.map(|value| unit.of(value))
    }

    pub fn told(self, at: &At, unit: Unit) -> String {
        match self.of(at, unit) {
            // A degree sign stands right after its number.
            Some(angle) if self == Self::Angle && unit == Unit::Degrees => told_angle(angle),
            Some(value) => told(value, &self.unit(unit)),
            None => "not known here".into(),
        }
    }
}

/// How long a turn took, for the panel and for the saved table.
pub fn round(round: &Round) -> [String; 2] {
    [
        format!("Period: {}", told(round.period, "s")),
        format!("Frequency: {}", told(round.frequency, "Hz")),
    ]
}

pub fn about_round(round: &Round) -> String {
    let many = format!("Timed over {} whole turns.", round.turns);
    match round.is_steady {
        None => format!("Timed over 1 whole turn. {ONE}"),
        Some(true) => many,
        Some(false) => format!("{many} {AVERAGE}"),
    }
}

/// What the numbers mean and what ± leaves out.
pub fn about(session: &Session, about: About, is_followed: bool) -> Vec<String> {
    let point = match about {
        About::Origin => "placing the origin on the right spot",
        About::Place { .. } => "clicking the point",
        About::Object { .. } => "finding the other object",
    };
    let camera = match session.analysis().coverage().tilt {
        Tilt::NotCorrected | Tilt::Steadied { .. } => {
            "a camera that did not face the turning squarely"
        }
        Tilt::Corrected => "turning that is not in the plane of the rectangle",
        Tilt::AlongRuler => "a camera turned to one side of the ruler",
    };
    let followed = match is_followed {
        true => " It allows for the way that followed places are off together.",
        false => "",
    };
    vec![
        COUNTS.to_owned(),
        format!(
            "± allows for small errors in {point} and in the places of the object.{followed} It \
             does not cover a point that is not the real centre, {camera}, or a lens that bends \
             the picture."
        ),
    ]
}

/// One entry for each point of the chosen object, once there is a point to turn about.
pub fn columns(session: &Session, settings: &Settings, work: &Work) -> Vec<Column> {
    let Some(point) = settings.about else {
        return Vec::new();
    };
    let place = match point {
        About::Origin => "the origin of the axes".into(),
        About::Place { at } => {
            format!("a point clicked at x = {:.0}, y = {:.0} pixels", at.x, at.y)
        }
        About::Object { number } => {
            let object = session.objects().iter().find(|o| o.number == number);
            object.map_or("another object".into(), |object| object.name.clone())
        }
    };
    let mut said = vec![format!("Turning: angles are about {place}.")];
    if point == About::Origin && session.project().calibration.origin.is_none() {
        said.push(START.into());
    }
    said.extend(about(session, point, work.is_followed));
    said.extend(work.notes.iter().cloned());
    if let Some(found) = &work.round {
        let [period, frequency] = round(found);
        said.push(format!("{period}. {frequency}. {}", about_round(found)));
    }
    let note = said.join(" ");
    let column = |quantity: Quantity| {
        let values = work.rows.iter().map(|at| {
            let at = at.as_ref().ok()?;
            Value::measured(quantity.of(at, settings.unit)?)
        });
        let unit = quantity.unit(settings.unit);
        Column::numbers(
            &quantity.column(settings.unit),
            quantity.symbol(),
            &unit,
            values,
        )
        .with_note(&note)
    };
    Quantity::ALL.map(column).into()
}
