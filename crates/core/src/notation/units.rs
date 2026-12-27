//! Units for showing and typing.

use super::unit::{superscript, unit_text};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mass {
    #[serde(rename = "kg")]
    Kilograms,
    #[serde(rename = "g")]
    Grams,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Time {
    #[default]
    #[serde(rename = "s")]
    Seconds,
    #[serde(rename = "ms")]
    Milliseconds,
    #[serde(rename = "min")]
    Minutes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Angle {
    #[serde(rename = "degrees")]
    Degrees,
    #[serde(rename = "radians")]
    Radians,
}

/// The units of a project besides that of length, which its scale has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Units {
    /// Without one, kilograms, and grams for a small mass that was typed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass: Option<Mass>,
    #[serde(default, skip_serializing_if = "is_usual")]
    pub time: Time,
    /// Without one, what each tool has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<Angle>,
}

fn is_usual(time: &Time) -> bool {
    *time == Time::Seconds
}

/// How the numbers of one unit are shown in another.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    /// What it is shown in. Written as the first one was.
    pub unit: String,
    /// How many places the point moves to the right.
    places: i32,
    /// To multiply with and to divide by afterwards.
    times: f64,
    by: f64,
}

impl Mass {
    pub const ALL: [Self; 2] = [Self::Kilograms, Self::Grams];

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Kilograms => "kg",
            Self::Grams => "g",
        }
    }
}

impl Time {
    pub const ALL: [Self; 3] = [Self::Seconds, Self::Milliseconds, Self::Minutes];

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Seconds => "s",
            Self::Milliseconds => "ms",
            Self::Minutes => "min",
        }
    }
}

impl Angle {
    pub const ALL: [Self; 2] = [Self::Degrees, Self::Radians];

    pub fn symbol(self) -> &'static str {
        match self {
            Self::Degrees => "°",
            Self::Radians => "rad",
        }
    }
}

impl Units {
    pub(super) const NONE: Self = Self {
        mass: None,
        time: Time::Seconds,
        angle: None,
    };

    /// From a unit of the program, such as `m/s^2`, `m s⁻²` or `kg m s⁻¹`, to those chosen.
    /// Named units such as J, N and Hz stay, and so does one that is not clear, like
    /// `m/s kg`.
    pub fn turn(self, unit: &str) -> Turn {
        let mut turn = Turn {
            unit: unit.to_owned(),
            places: 0,
            times: 1.0,
            by: 1.0,
        };
        if self == Self::NONE {
            return turn;
        }
        let is_clear = !unit_text(unit).contains(['/', '(', ')', '^']);
        let Some(factors) = factors(unit).filter(|_| is_clear) else {
            return turn;
        };
        turn.unit.clear();
        for Factor {
            before,
            base,
            power,
        } in factors
        {
            turn.unit += before;
            turn.unit += self.other(base).unwrap_or(base);
            turn.take(base, self, power);
        }
        turn
    }

    /// What to write for a factor, if it is another one.
    fn other(self, base: &str) -> Option<&'static str> {
        Some(match base {
            "s" => self.time.symbol(),
            "kg" => self.mass?.symbol(),
            "°" | "rad" => self.angle?.symbol(),
            _ => return None,
        })
    }
}

impl Turn {
    fn take(&mut self, base: &str, units: Units, power: i32) {
        const HALF_TURN: f64 = 180.0;
        use std::f64::consts::PI;
        match (base, units.other(base)) {
            ("s", Some("ms")) | ("kg", Some("g")) => self.places += 3 * power,
            ("s", Some("min")) => self.scale(1.0, 60.0, power),
            ("rad", Some("°")) => self.scale(HALF_TURN, PI, power),
            ("°", Some("rad")) => self.scale(PI, HALF_TURN, power),
            _ => {}
        }
    }

    fn scale(&mut self, times: f64, by: f64, power: i32) {
        let (times, by) = if power < 0 { (by, times) } else { (times, by) };
        let power = power.abs();
        self.times *= times.powi(power);
        self.by *= by.powi(power);
    }

    /// Whether numbers stay as they are.
    pub fn is_none(&self) -> bool {
        self.places == 0 && self.times == self.by
    }

    pub fn value(&self, value: f64) -> f64 {
        if self.is_none() {
            return value;
        }
        shifted(value * self.times / self.by, self.places)
    }

    /// From what is shown back to what is kept.
    pub fn back(&self, value: f64) -> f64 {
        if self.is_none() {
            return value;
        }
        shifted(value, -self.places) * self.by / self.times
    }
}

/// Multiplying 1.1 by 1000 would add digits that nobody measured.
fn shifted(value: f64, places: i32) -> f64 {
    if places == 0 || !value.is_finite() {
        return value;
    }
    let (digits, power) = match format!("{value:e}").split_once('e') {
        Some((digits, power)) => (digits.to_owned(), power.parse().unwrap_or(0)),
        None => return value,
    };
    let power: i32 = power;
    format!("{digits}e{}", power + places)
        .parse()
        .unwrap_or(value)
}

struct Factor<'a> {
    /// What stands between the factor before and this one, with the power of that one.
    before: &'a str,
    /// Empty for what is left at the end.
    base: &'a str,
    power: i32,
}

/// The factors of a unit in the order in which they were written. `None` if a power cannot
/// be read.
fn factors(unit: &str) -> Option<Vec<Factor<'_>>> {
    let is_base = |c: char| c.is_alphabetic() || matches!(c, '°' | '%');
    let mut found = Vec::new();
    let mut rest = unit;
    let mut is_below = false;
    while let Some(start) = rest.find(is_base) {
        let (before, after) = rest.split_at(start);
        is_below |= before.contains('/');
        let end = after.find(|c| !is_base(c)).unwrap_or(after.len());
        let (base, after) = after.split_at(end);
        let raised = after.split([' ', '/', '·', '*']).next().unwrap_or_default();
        let power = power(raised)?;
        found.push(Factor {
            before,
            base,
            power: if is_below { -power } else { power },
        });
        rest = after;
    }
    found.push(Factor {
        before: rest,
        base: "",
        power: 0,
    });
    Some(found)
}

fn power(raised: &str) -> Option<i32> {
    match raised.strip_prefix('^') {
        Some(power) => power.parse().ok().filter(|n: &i32| n.abs() < 100),
        None if raised.is_empty() => Some(1),
        None => (-99..=99).find(|n| superscript(*n) == raised),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(mass: Option<Mass>, time: Time, angle: Option<Angle>) -> Units {
        Units { mass, time, angle }
    }

    #[test]
    fn a_unit_follows_with_all_its_powers() {
        let fine = units(Some(Mass::Grams), Time::Milliseconds, Some(Angle::Degrees));
        for (unit, value, other, turned) in [
            ("s", 1.1, "ms", 1100.0),
            ("s", 0.057, "ms", 57.0),
            ("m/s", 2.0, "m/ms", 0.002),
            ("m/s^2", 9.81, "m/ms^2", 9.81e-6),
            ("m s⁻²", 9.81, "m ms⁻²", 9.81e-6),
            ("1/s", 5.0, "1/ms", 0.005),
            ("s⁻¹", 5.0, "ms⁻¹", 0.005),
            ("kg m s⁻¹", 0.25, "g m ms⁻¹", 0.25),
            ("kg", 0.0082, "g", 8.2),
            ("rad", std::f64::consts::PI, "°", 180.0),
            ("m", 3.0, "m", 3.0),
            ("J", 3.0, "J", 3.0),
            ("Hz", 3.0, "Hz", 3.0),
            ("ms", 3.0, "ms", 3.0),
            ("", 3.0, "", 3.0),
        ] {
            let turn = fine.turn(unit);
            assert_eq!(
                (turn.unit.as_str(), turn.value(value)),
                (other, turned),
                "{unit}"
            );
            assert!((turn.back(turned) - value).abs() < 1e-12 * value, "{unit}");
        }
        let long = units(None, Time::Minutes, Some(Angle::Radians));
        for (unit, value, other, turned) in [
            ("s", 90.0, "min", 1.5),
            ("m/s", 2.0, "m/min", 120.0),
            ("m/s^2", 1.0, "m/min^2", 3600.0),
            ("° s⁻¹", 180.0, "rad min⁻¹", 60.0 * std::f64::consts::PI),
            ("kg", 2.0, "kg", 2.0),
        ] {
            let turn = long.turn(unit);
            assert_eq!(turn.unit, other);
            assert!(
                (turn.value(value) - turned).abs() < 1e-12 * turned,
                "{unit}"
            );
        }
    }

    /// Doing it twice changes nothing more, so nobody has to know whether it was done.
    #[test]
    fn a_unit_that_has_been_turned_stays() {
        for time in Time::ALL {
            for angle in Angle::ALL {
                let units = units(Some(Mass::Grams), time, Some(angle));
                for unit in ["m/s^2", "kg m s⁻¹", "rad", "° s⁻¹"] {
                    let once = units.turn(unit).unit;
                    let twice = units.turn(&once);
                    assert_eq!(twice.unit, once);
                    assert!(twice.is_none(), "{once}");
                }
            }
        }
    }

    #[test]
    fn a_unit_that_is_not_clear_is_left_alone() {
        let units = units(Some(Mass::Grams), Time::Milliseconds, Some(Angle::Degrees));
        for unit in ["m/s kg", "(s)", "s^x", "s2", "m/(s)", "s^999"] {
            let turn = units.turn(unit);
            assert_eq!(turn.unit, unit);
            assert!(turn.is_none(), "{unit}");
        }
    }

    #[test]
    fn without_a_choice_every_unit_stays() {
        for unit in ["s", "m/s^2", " kg ", "°", "m/s kg", "="] {
            let turn = Units::default().turn(unit);
            assert_eq!((turn.unit.as_str(), turn.is_none()), (unit, true));
        }
    }
}
