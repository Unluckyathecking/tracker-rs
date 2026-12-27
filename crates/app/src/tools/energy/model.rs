//! What the energy tool saves, and the energies of the points.

use super::words;
use super::work::{G, Given, HALF, Moving, Verdict};
use crate::model::{Session, Unit};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use tracker_core::analysis::{Quantity, Row};
use tracker_core::calibration::{Calibration, Scale};
use tracker_core::expr::Expr;
use tracker_core::geom::{Measured, Point};
use tracker_core::notation::{self, typed, typed_mass_places, written};
use tracker_core::stats::calculate;
use tracker_core::table::{Column, Value};

pub const KEY: &str = "energy";

/// More objects than the window shows.
const MOST: usize = 1000;

/// In kilograms, from a speck of dust to a mountain.
const MASSES: std::ops::RangeInclusive<f64> = 1e-12..=1e12;

/// In metres a second squared.
const GRAVITY: std::ops::RangeInclusive<f64> = 1e-6..=1e6;

/// Axes turned by less than this, in radians, are as they were. It is a twentieth of a
/// degree, and moves a height by a thousandth of how far to the side it is.
const TURNED: f64 = 9e-4;

/// What one object has.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mass {
    /// The number of the object, which stays its own when others are removed.
    pub object: u32,
    pub kilograms: f64,
    /// What stands after ±, or 0 if nothing was typed.
    pub half: f64,
}

/// What the user said of the axes, which holds until they are turned again.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upright {
    /// Of the axes when it was said.
    pub angle: f64,
    /// The corners of the rectangle that they ran along then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<[Point; 4]>,
    pub is_up: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub masses: Vec<Mass>,
    /// If it is not [`G`].
    pub gravity: Option<f64>,
    pub upright: Option<Upright>,
}

impl Mass {
    fn makes_sense(&self) -> bool {
        MASSES.contains(&self.kilograms) && (0.0..self.kilograms).contains(&self.half)
    }

    fn measured(&self) -> Measured {
        Measured::new(self.kilograms, self.half / HALF)
    }
}

impl Settings {
    pub fn of(session: &Session) -> Result<Self, String> {
        let settings: Self = session.part(KEY)?;
        let mut objects: Vec<u32> = settings.masses.iter().map(|mass| mass.object).collect();
        objects.sort_unstable();
        objects.dedup();
        let is_right = settings.masses.len() <= MOST
            && objects.len() == settings.masses.len()
            && settings.masses.iter().all(Mass::makes_sense)
            && settings.gravity.is_none_or(|g| GRAVITY.contains(&g))
            && settings.upright.is_none_or(|said| said.angle.is_finite());
        if is_right {
            Ok(settings)
        } else {
            Err("What this project says about masses makes no sense, so no energy is shown.".into())
        }
    }

    pub fn gravity(&self) -> f64 {
        self.gravity.unwrap_or(G)
    }

    /// The mass typed here, or else the one that the project came with.
    pub fn mass(&self, session: &Session, object: u32) -> Option<Mass> {
        let typed = self.masses.iter().find(|mass| mass.object == object);
        typed.copied().or_else(|| {
            let listed = session.objects().iter().find(|o| o.number == object)?;
            let known = session.project().objects.get(listed.place)?.mass?;
            let mass = Mass {
                object,
                kilograms: known.value,
                half: HALF * known.sigma,
            };
            mass.makes_sense().then_some(mass)
        })
    }

    /// Whether y counts as the height. Turned axes may follow a slope, or put right a
    /// camera that was held at an angle, and only the user knows which. So may a rectangle.
    pub fn is_upright(&self, session: &Session) -> bool {
        let calibration = &session.project().calibration;
        match self.upright {
            Some(said) if said.angle == calibration.angle && said.along == along(calibration) => {
                said.is_up
            }
            _ => goes_without_saying(calibration),
        }
    }

    fn save(&self, session: &mut Session, label: &'static str) -> Result<(), String> {
        session.set_part(KEY, label, self)
    }

    pub fn set_upright(session: &mut Session, is_up: bool) -> Result<(), String> {
        let mut settings = Self::of(session)?;
        let calibration = &session.project().calibration;
        // Only what would not go without saying.
        settings.upright = (is_up != goes_without_saying(calibration)).then(|| Upright {
            angle: calibration.angle,
            along: along(calibration),
            is_up,
        });
        settings.save(session, "which way is up")
    }

    /// With nothing typed it is the usual one again.
    pub fn set_gravity(session: &mut Session, text: &str) -> Result<(), String> {
        let mut settings = Self::of(session)?;
        let gravity = read_gravity(text)?.filter(|g| *g != G);
        if settings.gravity == gravity {
            return Ok(());
        }
        settings.gravity = gravity;
        settings.save(session, "value of g")
    }

    /// With nothing typed the object has no mass.
    pub fn set_mass(session: &mut Session, object: u32, text: &str) -> Result<(), String> {
        let mut settings = Self::of(session)?;
        let before = settings.mass(session, object);
        let mass = match read_mass(text)? {
            Some(kilograms) => {
                let half = before.map_or(0.0, |mass| mass.half);
                if half >= kilograms {
                    return Err(format!(
                        "The ± is {half} kg, which is not smaller than that. Change it first."
                    ));
                }
                Some(Mass {
                    object,
                    kilograms,
                    half,
                })
            }
            None => None,
        };
        settings.put(session, object, before, mass)
    }

    /// How far out the mass could be. With nothing typed it is taken as exact.
    pub fn set_half(session: &mut Session, object: u32, text: &str) -> Result<(), String> {
        let mut settings = Self::of(session)?;
        let half = match text.trim() {
            "0" => 0.0,
            text => read_mass(text)
                .map_err(|_| "Type how far out the mass could be, such as 0.001 kg or 1 g.")?
                .unwrap_or(0.0),
        };
        let before = settings.mass(session, object);
        let Some(mass) = before else {
            return if half == 0.0 {
                Ok(())
            } else {
                Err("Type the mass first.".into())
            };
        };
        if half >= mass.kilograms {
            return Err(
                "This has to be smaller than the mass. Type its unit too, such as 1 g.".into(),
            );
        }
        settings.put(session, object, before, Some(Mass { half, ..mass }))
    }

    fn put(
        &mut self,
        session: &mut Session,
        object: u32,
        before: Option<Mass>,
        mass: Option<Mass>,
    ) -> Result<(), String> {
        let is_listed = |number| session.objects().iter().any(|o| o.number == number);
        if before == mass || !is_listed(object) {
            return Ok(());
        }
        // Those of objects that are gone are of no more use.
        self.masses
            .retain(|m| m.object != object && is_listed(m.object));
        self.masses.extend(mass);
        self.save(session, "mass of an object")
    }
}

/// The corners of the rectangle that the axes run along, if there is one.
fn along(calibration: &Calibration) -> Option<[Point; 4]> {
    match calibration.scale {
        Some(Scale::Rectangle { corners, .. }) => Some(corners),
        Some(Scale::Line { .. }) | None => None,
    }
}

/// Whether y is up as long as nobody says otherwise.
fn goes_without_saying(calibration: &Calibration) -> bool {
    !is_turned(calibration.angle) && !calibration.has_rectangle()
}

fn is_turned(angle: f64) -> bool {
    (angle - TAU * (angle / TAU).round()).abs() > TURNED
}

/// A number as people type it, with a comma or a point.
fn number(text: &str) -> Option<Result<f64, String>> {
    let text = &*match typed(text) {
        Ok(text) => text,
        Err(asks) => return Some(Err(asks)),
    };
    if let Some((whole, rest)) = text.split_once(',')
        && !whole.trim_start_matches('0').is_empty()
        && rest.len() == 3
        && rest.bytes().all(|c| c.is_ascii_digit())
    {
        return Some(Err(format!(
            "{text} could mean {whole}{rest} or {whole}.{rest}. Type the one you mean."
        )));
    }
    let number: f64 = text.replace(',', ".").parse().ok()?;
    number.is_finite().then_some(Ok(number))
}

/// In kilograms, or nothing if nothing was typed. A number without a unit is in the one
/// that was chosen for masses.
fn read_mass(text: &str) -> Result<Option<f64>, String> {
    const EXAMPLE: &str = "Type a mass above zero, such as 0.058 kg or 58 g.";
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let digits = text.trim_end_matches(|c: char| c.is_alphabetic() || c.is_whitespace());
    let places = match text[digits.len()..].trim().to_lowercase().as_str() {
        "" => typed_mass_places(),
        "kg" | "kgs" | "kilogram" | "kilograms" => 0,
        "g" | "gram" | "grams" => -3,
        "mg" | "milligram" | "milligrams" => -6,
        _ => return Err(written(EXAMPLE)),
    };
    let number = number(digits).ok_or_else(|| written(EXAMPLE))??;
    // Dividing would make 8.2 g 0.008199999999999999 kg.
    let kilograms: f64 = format!("{number}e{places}")
        .parse()
        .map_err(|_| written(EXAMPLE))?;
    if MASSES.contains(&kilograms) {
        Ok(Some(kilograms))
    } else {
        Err(written(EXAMPLE))
    }
}

fn read_gravity(text: &str) -> Result<Option<f64>, String> {
    const EXAMPLE: &str = "Type g as a number above zero, such as 9.81.";
    let mut text = text.trim();
    let own = super::words::gravity_unit();
    let mut is_shown = true;
    for unit in ["m/s²", "m/s^2", "m/s2", "m s⁻²", "N/kg", &own] {
        if let Some(rest) = text.strip_suffix(unit) {
            text = rest.trim_end();
            is_shown = unit == own;
        }
    }
    if text.is_empty() {
        return Ok(None);
    }
    let g = number(text).ok_or_else(|| written(EXAMPLE))??;
    // Without a unit it is in the one beside the box.
    let g = match is_shown {
        true => notation::now().units.turn("m s⁻²").back(g),
        false => g,
    };
    if GRAVITY.contains(&g) {
        Ok(Some(g))
    } else {
        Err(written(EXAMPLE))
    }
}

/// Metres in the project's unit of length, or why there is no energy at all.
pub fn metres(session: &Session) -> Result<f64, String> {
    let calibration = &session.project().calibration;
    if calibration.scale.is_none() {
        return Err(
            "Energy needs real lengths. Set a known length first, at the Length step.".into(),
        );
    }
    let unit = Unit::from_symbol(&calibration.unit);
    unit.and_then(|unit| unit.turn(1.0, Unit::Metres))
        .ok_or_else(|| {
            "Energy needs lengths in m, cm or mm. Set the length again in one of these.".into()
        })
}

/// The energies of a point. The last two are missing if y is not the height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Energies {
    pub kinetic: Measured,
    pub potential: Option<Measured>,
    pub sum: Option<Measured>,
}

/// Everything that the energies of the chosen object are worked out from.
pub struct Work<'a> {
    session: &'a Session,
    pub settings: Settings,
    pub mass: Mass,
    given: Given,
    metres: f64,
    pub is_upright: bool,
}

/// How the sum changed over the clip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub from: f64,
    pub to: f64,
    pub by: Measured,
    pub verdict: Verdict,
}

impl<'a> Work<'a> {
    /// `None` without a mass, or if no energy can be worked out.
    pub fn of(session: &'a Session) -> Option<Self> {
        let settings = Settings::of(session).ok()?;
        let metres = metres(session).ok()?;
        let mass = settings.mass(session, session.chosen_object().number)?;
        let scale = session.analysis().scale_error;
        Some(Self {
            session,
            mass,
            given: Given {
                mass: mass.measured(),
                g: settings.gravity(),
                scale: scale.is_finite().then_some(scale),
            },
            metres,
            is_upright: settings.is_upright(session),
            settings,
        })
    }

    fn in_metres(&self, length: Measured) -> Measured {
        Measured::new(length.value * self.metres, length.sigma * self.metres)
    }

    fn moving(&self, row: &Row) -> Option<Moving> {
        let velocity = row.state.velocity?;
        let whole = |quantity| {
            let found = self.session.analysis().value(row, quantity)?;
            Some(self.in_metres(found))
        };
        Some(Moving {
            velocity: [velocity.x, velocity.y].map(|v| self.in_metres(v)),
            speed_sigma: whole(Quantity::Speed)?.sigma,
            height: whole(Quantity::Y)?,
        })
    }

    /// Nothing for a point without a speed.
    pub fn at(&self, row: &Row) -> Option<Energies> {
        let moving = self.moving(row)?;
        let if_upright = |energy| self.is_upright.then_some(energy).flatten();
        Some(Energies {
            kinetic: self.given.kinetic(&moving)?,
            potential: if_upright(self.given.potential(&moving)),
            sum: if_upright(self.given.sum(&moving)),
        })
    }

    /// From the first point with a speed to the last.
    pub fn change(&self) -> Option<Change> {
        if !self.is_upright {
            return None;
        }
        let analysis = self.session.analysis();
        let mut rows = analysis.rows.iter().filter(|r| r.state.velocity.is_some());
        let (first, last) = (rows.next()?, rows.next_back()?);
        // The core knows which errors both heights share, such as that of the zero.
        let (times, heights) = analysis.readings(Quantity::Y);
        let height = |row: &Row| {
            let k = times.iter().position(|time| *time == row.state.time)?;
            heights.get(k).cloned()
        };
        let rise = Expr::parse("b - a", &["a", "b"]).ok()?;
        let rise = calculate(&rise, &[height(first)?, height(last)?]).ok()?;
        let rise = self.in_metres(rise.reading.measured());
        let (from, to) = (self.moving(first)?, self.moving(last)?);
        let by = self.given.change(&from, &to, rise)?;
        Some(Change {
            from: first.state.time,
            to: last.state.time,
            by,
            verdict: Verdict::of(by),
        })
    }
}

pub fn has_to_check(session: &Session) -> bool {
    session.analysis().rows.iter().any(|row| row.to_check)
}

/// Why nothing is to be said of a change, although it can be worked out.
pub fn why_no_verdict(session: &Session) -> Option<&'static str> {
    let analysis = session.analysis();
    if analysis.distance_doubt.is_some() {
        Some("The lengths are wrong, so this does not tell whether the sum changed.")
    } else if analysis.doubts.iter().any(|doubt| doubt.is_warning()) {
        Some("The points are in doubt, so this does not tell whether the sum changed.")
    } else if has_to_check(session) && !session.is_check_advice() {
        Some(
            "Some places have not been checked, so this does not tell whether the sum \
             changed. Check them first.",
        )
    } else {
        None
    }
}

/// An entry for each point of the chosen object, once it has a mass.
pub fn columns(session: &Session) -> Vec<Column> {
    let Some(work) = Work::of(session) else {
        return Vec::new();
    };
    let rows = session.analysis().rows.iter();
    let all: Vec<Option<Energies>> = rows.map(|row| work.at(row)).collect();
    let column = |name, symbol, note: &str, of: fn(&Energies) -> Option<Measured>| {
        let values = all.iter().map(|at| Value::measured(of(at.as_ref()?)?));
        Column::numbers(name, symbol, "J", values).with_note(note)
    };
    let note = words::note(session, &work);
    let mut columns = vec![column("Kinetic energy", "Ek", &note, |e| Some(e.kinetic))];
    if work.is_upright {
        columns.push(column("Change in potential energy", "ΔEp", &note, |e| {
            e.potential
        }));
        columns.push(column(
            "Kinetic energy and change in potential energy",
            "(Ek + ΔEp)",
            &note,
            |e| e.sum,
        ));
    }
    columns
}
