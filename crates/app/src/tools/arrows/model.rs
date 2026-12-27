//! What the arrows tool saves.

use super::mass::{self, Mass};
use super::steps;
use crate::model::{Session, Unit};
use serde::{Deserialize, Serialize};
use tracker_core::analysis::unit;

pub const KEY: &str = "arrows";

/// More objects than the window shows.
const MOST: usize = 1000;

/// What an arrow can stand for, in the order of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Velocity,
    Acceleration,
    Momentum,
    /// Mass times acceleration.
    Force,
}

impl Kind {
    pub const ALL: [Self; 4] = [
        Self::Velocity,
        Self::Acceleration,
        Self::Momentum,
        Self::Force,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Velocity => "Velocity",
            Self::Acceleration => "Acceleration",
            Self::Momentum => "Momentum",
            Self::Force => "Net force",
        }
    }

    /// Beside its arrow and its numbers.
    pub fn letter(self) -> &'static str {
        match self {
            Self::Velocity => "v",
            Self::Acceleration => "a",
            Self::Momentum => "p",
            Self::Force => "F",
        }
    }

    pub fn needs_mass(self) -> bool {
        matches!(self, Self::Momentum | Self::Force)
    }

    pub fn comes_from_speed(self) -> bool {
        matches!(self, Self::Velocity | Self::Momentum)
    }

    /// What its size is in, for a project with lengths in `length`.
    pub fn unit(self, length: &str) -> String {
        match self {
            Self::Velocity => unit(length, 1, -1),
            Self::Acceleration => unit(length, 1, -2),
            Self::Momentum => "kg m/s".into(),
            Self::Force => "N".into(),
        }
    }
}

/// Whether and how one kind of arrow is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Look {
    pub is_on: bool,
    /// The length that stands for 1 of its unit, in metres for a momentum or a force and in
    /// the project's own length for the others. That makes it the same number in any unit of
    /// length. If there is none, one is chosen to suit the clip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub velocity: Look,
    pub acceleration: Look,
    pub momentum: Look,
    pub force: Look,
    /// Whether the frames before the one on show have their arrows too.
    pub every_frame: bool,
    /// Whether they stay on the video when the tool is put away.
    pub stay: bool,
    pub masses: Vec<Mass>,
}

impl Default for Settings {
    /// Taking up the tool shows something at once.
    fn default() -> Self {
        Self {
            velocity: Look {
                is_on: true,
                length: None,
            },
            acceleration: Look::default(),
            momentum: Look::default(),
            force: Look::default(),
            every_frame: false,
            stay: false,
            masses: Vec::new(),
        }
    }
}

impl Settings {
    pub fn of(session: &Session) -> Result<Self, String> {
        let settings: Self = session.part(KEY)?;
        let mut objects: Vec<u32> = settings.masses.iter().map(|mass| mass.object).collect();
        objects.sort_unstable();
        objects.dedup();
        let lengths = Kind::ALL.map(|kind| settings.look(kind).length);
        let is_right = settings.masses.len() <= MOST
            && objects.len() == settings.masses.len()
            && settings.masses.iter().all(Mass::makes_sense)
            && lengths.iter().flatten().all(|l| steps::RANGE.contains(l));
        if is_right {
            Ok(settings)
        } else {
            Err("The arrows in this project make no sense, so they are not shown.".into())
        }
    }

    pub fn look(&self, kind: Kind) -> Look {
        match kind {
            Kind::Velocity => self.velocity,
            Kind::Acceleration => self.acceleration,
            Kind::Momentum => self.momentum,
            Kind::Force => self.force,
        }
    }

    fn look_mut(&mut self, kind: Kind) -> &mut Look {
        match kind {
            Kind::Velocity => &mut self.velocity,
            Kind::Acceleration => &mut self.acceleration,
            Kind::Momentum => &mut self.momentum,
            Kind::Force => &mut self.force,
        }
    }

    fn change(
        session: &mut Session,
        label: &'static str,
        change: impl FnOnce(&mut Self),
    ) -> Result<(), String> {
        let before = Self::of(session)?;
        let mut settings = before.clone();
        change(&mut settings);
        if settings == before {
            return Ok(());
        }
        session.set_part(KEY, label, &settings)
    }

    pub fn turn(session: &mut Session, kind: Kind, is_on: bool) -> Result<(), String> {
        Self::change(session, "arrows on the video", |s| {
            s.look_mut(kind).is_on = is_on;
        })
    }

    pub fn set_length(session: &mut Session, kind: Kind, length: f64) -> Result<(), String> {
        Self::change(session, "length of the arrows", |s| {
            s.look_mut(kind).length = Some(length);
        })
    }

    /// Lengths that suit the clip, as at first.
    pub fn forget_lengths(session: &mut Session) -> Result<(), String> {
        Self::change(session, "length of the arrows", |s| {
            for kind in Kind::ALL {
                s.look_mut(kind).length = None;
            }
        })
    }

    pub fn has_lengths(&self) -> bool {
        Kind::ALL.iter().any(|k| self.look(*k).length.is_some())
    }

    pub fn set_every_frame(session: &mut Session, every: bool) -> Result<(), String> {
        Self::change(session, "frames with arrows", |s| s.every_frame = every)
    }

    pub fn set_stay(session: &mut Session, stay: bool) -> Result<(), String> {
        Self::change(session, "keeping the arrows", |s| s.stay = stay)
    }

    /// The mass typed here, or else the one that the project came with.
    pub fn mass(&self, session: &Session, object: u32) -> Option<Mass> {
        let typed = self.masses.iter().find(|mass| mass.object == object);
        typed.copied().or_else(|| {
            let listed = session.objects().iter().find(|o| o.number == object)?;
            let known = session.project().objects.get(listed.place)?.mass?;
            let mass = Mass::known(object, known);
            mass.makes_sense().then_some(mass)
        })
    }

    /// With nothing typed the object has no mass.
    pub fn set_mass(session: &mut Session, object: u32, text: &str) -> Result<(), String> {
        let before = Self::of(session)?.mass(session, object);
        let mass = match mass::read(text)? {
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
        Self::put(session, object, before, mass)
    }

    /// How far out the mass could be. With nothing typed it is taken as exact.
    pub fn set_half(session: &mut Session, object: u32, text: &str) -> Result<(), String> {
        let half = mass::read_half(text)?;
        let before = Self::of(session)?.mass(session, object);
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
        Self::put(session, object, before, Some(Mass { half, ..mass }))
    }

    fn put(
        session: &mut Session,
        object: u32,
        before: Option<Mass>,
        mass: Option<Mass>,
    ) -> Result<(), String> {
        let numbers: Vec<u32> = session.objects().iter().map(|o| o.number).collect();
        if before == mass || !numbers.contains(&object) {
            return Ok(());
        }
        Self::change(session, "mass for the arrows", |s| {
            // Those of objects that are gone are of no more use.
            s.masses
                .retain(|m| m.object != object && numbers.contains(&m.object));
            s.masses.extend(mass);
        })
    }
}

/// Metres in the project's unit of length, or why there is no momentum and no force.
pub fn metres(session: &Session) -> Result<f64, &'static str> {
    let calibration = &session.project().calibration;
    if calibration.scale.is_none() {
        return Err(
            "Momentum and net force need real lengths. Set a known length first, at the \
             Length step.",
        );
    }
    let unit = Unit::from_symbol(&calibration.unit);
    unit.and_then(|unit| unit.turn(1.0, Unit::Metres)).ok_or(
        "Momentum and net force need lengths in m, cm or mm. Set the length again in one of \
         these.",
    )
}
