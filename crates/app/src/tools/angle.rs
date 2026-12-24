//! Angles as the measuring tools show them. All of them use the same unit.

use crate::model::{Session, told};
use eframe::egui::Ui;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use tracker_core::geom::Measured;
use tracker_core::measure::{Reading, unwound};
use tracker_core::table::{Column, Value};

const KEY: &str = "angle-unit";

/// Said once an angle has gone past half a turn.
pub const TURNS: &str = "Past half a turn, an angle is counted on from the point before. That \
                         is wrong if it turned more than half way round between two points, as \
                         it can where points are missing.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AngleUnit {
    #[default]
    Degrees,
    Radians,
}

impl AngleUnit {
    pub fn of(session: &Session) -> Self {
        session.part(KEY).unwrap_or_default()
    }

    fn other(self) -> Self {
        match self {
            Self::Degrees => Self::Radians,
            Self::Radians => Self::Degrees,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Degrees => "degrees",
            Self::Radians => "radians",
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Degrees => "°",
            Self::Radians => "rad",
        }
    }

    /// How many of it there are in half a turn.
    fn half_turn(self) -> f64 {
        match self {
            Self::Degrees => 180.0,
            Self::Radians => PI,
        }
    }

    fn from_radians(self, angle: Measured) -> Measured {
        let each = self.half_turn() / PI;
        Measured::new(angle.value * each, angle.sigma * each)
    }

    /// The angle with its uncertainty, without the unit.
    fn number(self, angle: Measured) -> String {
        told(self.from_radians(angle), "")
    }

    /// The angle with its uncertainty and unit.
    pub fn told(self, angle: Measured) -> String {
        let number = self.number(angle);
        match self {
            Self::Degrees => format!("{number}°"),
            Self::Radians => format!("{number} rad"),
        }
    }

    /// A column of angles, with whole turns counted on.
    pub fn column(self, name: &str, angles: &[Option<Reading>]) -> Column {
        let known: Vec<f64> = angles.iter().flatten().map(|angle| angle.value).collect();
        let mut counted = unwound(&known).into_iter();
        let values = angles.iter().map(|angle| {
            let sigma = angle.as_ref()?.measured().sigma;
            Value::measured(self.from_radians(Measured::new(counted.next()?, sigma)))
        });
        Column::numbers(name, "", self.symbol(), values)
    }

    /// Whether an angle in this column has gone past half a turn.
    pub fn has_turned(self, column: &Column) -> bool {
        let mut values = (0..column.len()).filter_map(|row| column.value(row));
        values.any(|value| value.value().abs() > 1.000_001 * self.half_turn())
    }
}

/// An angle whose unit can be clicked to change it, everywhere.
pub fn show(ui: &mut Ui, session: &mut Session, name: &str, angle: Measured) -> Result<(), String> {
    let unit = AngleUnit::of(session);
    let mut done = Ok(());
    ui.horizontal(|ui| {
        ui.label(unit.number(angle));
        let button = ui.small_button(unit.name());
        let button = button.on_hover_text(format!("Change to {}", unit.other().name()));
        if button.accessible_name(format!("Unit of {name}")).clicked() {
            done = session.set_part(KEY, "unit of angles", &unit.other());
        }
    });
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::session;

    #[test]
    fn an_angle_is_told_in_the_unit_that_was_chosen() {
        let angle = Measured::new(PI / 6.0, 0.01 / 1.96);
        assert_eq!(AngleUnit::Degrees.told(angle), "30.00 ± 0.57°");
        assert_eq!(AngleUnit::Radians.told(angle), "0.524 ± 0.010 rad");
        let mut session = session();
        assert_eq!(AngleUnit::of(&session), AngleUnit::Degrees);
        session.set_part(KEY, "", &AngleUnit::Radians).unwrap();
        assert_eq!(AngleUnit::of(&session), AngleUnit::Radians);
        session.undo();
        assert_eq!(AngleUnit::of(&session), AngleUnit::Degrees);
    }

    #[test]
    fn whole_turns_are_counted_and_gaps_stay() {
        let at = |degrees: f64| {
            Some(Reading {
                value: degrees.to_radians(),
                placing: 0.01,
                scale: 0.0,
            })
        };
        let column = |angles: &[Option<Reading>]| AngleUnit::Degrees.column("Angle 1", angles);
        let turning = column(&[at(100.0), at(170.0), None, at(-120.0), at(-60.0)]);
        let value = |row: usize| turning.value(row).map(|v| v.value().round());
        let found: Vec<_> = (0..5).map(value).collect();
        let expected = [Some(100.0), Some(170.0), None, Some(240.0), Some(300.0)];
        assert_eq!(found, expected);
        assert!(AngleUnit::Degrees.has_turned(&turning));
        assert!(!AngleUnit::Degrees.has_turned(&column(&[at(180.0), at(170.0)])));
        assert_eq!(turning.heading(), "Angle 1 / °");
    }
}
