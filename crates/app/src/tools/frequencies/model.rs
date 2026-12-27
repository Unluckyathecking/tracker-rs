//! What the tool saves, and what it looks for frequencies in.

use crate::model::Session;
use serde::{Deserialize, Serialize};
use tracker_core::analysis::Quantity;
use tracker_core::spectrum::MIN_POINTS;

pub const KEY: &str = "frequencies";

/// More would take minutes.
pub const MOST_POINTS: usize = 3000;

/// What to look in. The size of a speed or an acceleration is not among them, as it is the
/// same on the way there and back, and so has twice the frequency of any swing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Source {
    X,
    Y,
    Vx,
    Vy,
    Ax,
    Ay,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Nothing until somebody chooses, and then the position that changes most.
    pub source: Option<Source>,
    /// Draw all of the frequencies that were tried, and not only those around what was found.
    pub is_whole: bool,
}

impl Source {
    pub const ALL: [Self; 6] = [Self::X, Self::Y, Self::Vx, Self::Vy, Self::Ax, Self::Ay];

    pub fn quantity(self) -> Quantity {
        match self {
            Self::X => Quantity::X,
            Self::Y => Quantity::Y,
            Self::Vx => Quantity::Vx,
            Self::Vy => Quantity::Vy,
            Self::Ax => Quantity::Ax,
            Self::Ay => Quantity::Ay,
        }
    }

    pub fn name(self) -> &'static str {
        self.quantity().on_axis()
    }

    pub fn is_position(self) -> bool {
        matches!(self, Self::X | Self::Y)
    }

    /// Whether it is about the height, which a pendulum changes twice in each swing.
    pub fn is_up(self) -> bool {
        matches!(self, Self::Y | Self::Vy | Self::Ay)
    }
}

impl Settings {
    pub fn of(session: &Session) -> Result<Self, String> {
        session.part(KEY)
    }

    pub fn source(&self, session: &Session) -> Source {
        self.source.unwrap_or_else(|| {
            let [x, y] = [Quantity::X, Quantity::Y].map(|quantity| reach(session, quantity));
            if x > y { Source::X } else { Source::Y }
        })
    }

    pub fn choose(session: &mut Session, source: Source) -> Result<(), String> {
        let source = Some(source);
        let settings = Self {
            source,
            ..Self::of(session)?
        };
        session.set_part(KEY, "choice of quantity for frequencies", &settings)
    }

    pub fn show_whole(session: &mut Session, is_whole: bool) -> Result<(), String> {
        let settings = Self {
            is_whole,
            ..Self::of(session)?
        };
        session.set_part(KEY, "range of frequencies shown", &settings)
    }
}

/// From the smallest value to the largest.
pub fn reach(session: &Session, quantity: Quantity) -> f64 {
    let rows = session.analysis().rows.iter();
    let values = rows.filter_map(|row| Some(quantity.of(&row.state)?.value));
    let ends = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
        (low.min(value), high.max(value))
    });
    (ends.1 - ends.0).max(0.0)
}

pub fn why_not(session: &Session) -> Option<String> {
    let few = session.analysis().rows.len() < MIN_POINTS;
    let few = few.then(|| {
        format!("Follow the object first. To find frequencies takes at least {MIN_POINTS} points.")
    });
    let problem = session.problem().map(str::to_owned);
    Settings::of(session).err().or(problem).or(few)
}
