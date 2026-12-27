//! Quantities, units and numbers as text.

use super::runs::in_hundredths;
use super::{Analysis, Row};
use crate::calibration::{Calibration, Scale};
use crate::fit::Fit;
use crate::geom::Measured;
use crate::kinematics::State;
use crate::notation::written;
use crate::project::FitChoice;
use crate::table::{Coverage, Tilt, about_spread, about_to_check, beyond_spread};

/// Something that can be drawn against time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantity {
    X,
    Y,
    Vx,
    Vy,
    Speed,
    Ax,
    Ay,
    Acceleration,
}

impl Quantity {
    pub const ALL: [Self; 8] = [
        Self::X,
        Self::Y,
        Self::Vx,
        Self::Vy,
        Self::Speed,
        Self::Ax,
        Self::Ay,
        Self::Acceleration,
    ];

    pub fn symbol(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Vx => "vx",
            Self::Vy => "vy",
            Self::Speed => "speed",
            Self::Ax => "ax",
            Self::Ay => "ay",
            Self::Acceleration => "a",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::X => "Position along x",
            Self::Y => "Position along y",
            Self::Vx => "Velocity along x",
            Self::Vy => "Velocity along y",
            Self::Speed => "Speed",
            Self::Ax => "Acceleration along x",
            Self::Ay => "Acceleration along y",
            Self::Acceleration => "Size of the acceleration",
        }
    }

    /// What stands along the axis of a graph, with the symbol that equations use.
    pub fn on_axis(self) -> &'static str {
        match self {
            Self::X => "Position across, x",
            Self::Y => "Position up, y",
            Self::Vx => "Velocity across, vx",
            Self::Vy => "Velocity up, vy",
            Self::Speed => "Speed",
            Self::Ax => "Acceleration across, ax",
            Self::Ay => "Acceleration up, ay",
            Self::Acceleration => "Size of the acceleration",
        }
    }

    /// The position to draw first: up and down, unless the motion is nearly flat. Falling
    /// and throwing are what people film most, and there the height says more.
    pub fn clearest<'a>(objects: impl Iterator<Item = &'a [Row]> + Clone) -> Self {
        const NEARLY_FLAT: f64 = 0.2;
        let spread_of = |rows: &[Row], of: fn(&Row) -> f64| {
            let (low, high) = rows
                .iter()
                .map(of)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
                    (low.min(v), high.max(v))
                });
            (high - low).max(0.0)
        };
        // Of the one that moves most. How far apart they are says nothing about it.
        let spread = |of: fn(&Row) -> f64| {
            let each = objects.clone().map(|rows| spread_of(rows, of));
            each.fold(0.0, f64::max)
        };
        let across = spread(|r| r.state.position.x.value);
        let up = spread(|r| r.state.position.y.value);
        if up < NEARLY_FLAT * across {
            Self::X
        } else {
            Self::Y
        }
    }

    pub fn unit(self, length: &str) -> String {
        let seconds = match self {
            Self::X | Self::Y => 0,
            Self::Vx | Self::Vy | Self::Speed => -1,
            Self::Ax | Self::Ay | Self::Acceleration => -2,
        };
        unit(length, self.lengths(), seconds)
    }

    /// The power of length that it goes with, so how much an error of the scale does to it:
    /// 0 for an angle, 2 for the square of a speed.
    pub fn lengths(self) -> i32 {
        match self {
            Self::X | Self::Y => 1,
            Self::Vx | Self::Vy | Self::Speed => 1,
            Self::Ax | Self::Ay | Self::Acceleration => 1,
        }
    }

    /// Without the errors that neighbouring points share; see [`Analysis::value`].
    pub fn of(self, state: &State) -> Option<Measured> {
        match self {
            Self::X => Some(state.position.x),
            Self::Y => Some(state.position.y),
            Self::Vx => state.velocity.map(|v| v.x),
            Self::Vy => state.velocity.map(|v| v.y),
            Self::Speed => state.velocity.map(|v| v.magnitude()),
            Self::Ax => state.acceleration.map(|a| a.x),
            Self::Ay => state.acceleration.map(|a| a.y),
            Self::Acceleration => state.acceleration.map(|a| a.magnitude()),
        }
    }
}

/// A unit from powers of length and seconds, such as `m/s^2`.
pub fn unit(length: &str, lengths: i32, seconds: i32) -> String {
    let time = match seconds {
        1 | -1 => "s".to_owned(),
        n => format!("s^{}", n.abs()),
    };
    match (lengths, seconds) {
        (0, 0) => "rad".into(),
        (0, 1..) => time,
        (0, _) => format!("1/{time}"),
        (_, 0) => length.into(),
        (_, 1..) => format!("{length} {time}"),
        _ => format!("{length}/{time}"),
    }
}

pub(super) fn tilt(calibration: &Calibration) -> Tilt {
    match calibration.scale {
        Some(Scale::Rectangle { .. }) => Tilt::Corrected,
        _ if calibration.along_marks_uncertainty().is_some() => Tilt::AlongRuler,
        _ => Tilt::NotCorrected,
    }
}

impl Analysis {
    /// What the uncertainties in [`Analysis::table`] stand for. Show the notes with it.
    pub fn about_uncertainties(&self) -> String {
        let about = about_spread(self.tilt) + &self.about_table();
        if self.rows.iter().any(|row| row.to_check) {
            format!("{about} {}", about_to_check(self.reason))
        } else {
            about
        }
    }

    /// The part of [`Analysis::about_uncertainties`] and [`Analysis::about_fit`] that can
    /// wait until it is asked for, where there is little room.
    pub fn beyond_uncertainties(&self) -> String {
        beyond_spread(self.tilt)
    }

    fn about_table(&self) -> String {
        self.about("lengths, speeds and accelerations", "")
    }

    /// The same without what ± means, and in one line. [`Analysis::table`] carries it.
    pub fn coverage(&self) -> Coverage {
        let tracking = self.if_tracking_is_off().unwrap_or_default();
        // The notes are not in a file that is made from the table.
        let doubt = self.distance_doubt.as_deref().unwrap_or_default();
        let brief = format!("{doubt} {} {tracking}", self.not_covered);
        Coverage {
            tilt: self.tilt,
            full: format!("{doubt}{}", self.about_table())
                .trim_start()
                .to_owned(),
            brief: brief.trim().to_owned(),
        }
    }

    /// What the uncertainties of a curve's parameters stand for, as [`Fit::value`] shows them.
    pub fn about_fit(&self, choice: FitChoice, fit: &Fit) -> String {
        if fit.misses() {
            let mut about = "The curve misses the points, so the uncertainties of these values \
                             are not known."
                .to_owned();
            if !self.not_covered.is_empty() {
                about = format!("{about} {}", self.not_covered);
            }
            let given = self.taken_as_given();
            return format!(
                "{about} Any error in the times, {given} can make some of them wrong too."
            );
        }
        let (with, without): (Vec<_>, Vec<_>) = choice
            .parameters()
            .into_iter()
            .partition(|(_, lengths, _)| *lengths != 0);
        let names = |of: Vec<(String, i32, i32)>, last: &str| {
            let names: Vec<String> = of.into_iter().map(|(name, ..)| name).collect();
            listed(&names, last)
        };
        let them = if without.len() == 1 { "it" } else { "them" };
        let without = match names(without, "or") {
            none if none.is_empty() => none,
            some => format!(" The scale cannot change {some}, so its error is not in {them}."),
        };
        let about = self.about(&names(with, "and"), &without);
        about_spread(self.tilt) + &about
    }

    /// What the uncertainties of objects that were tracked don't cover, although they allow
    /// for errors that mostly pass within a few frames. Clicks are made one at a time, so
    /// places marked by hand don't have it. In one line, to go under a graph too.
    pub fn if_tracking_is_off(&self) -> Option<&'static str> {
        const LESS_CERTAIN: &str = "If tracking is off the same way for several frames, values \
                                    may be less certain than stated.";
        let tracked = self.rows.iter().any(|row| !row.by_hand);
        tracked.then_some(LESS_CERTAIN)
    }

    /// `with` is what the scale changes, and `without` a sentence on the rest.
    fn about(&self, with: &str, without: &str) -> String {
        let scale = if !self.marked.is_empty() {
            // A corrected lens can change phases and periods too.
            format!(
                " ± includes the error of placing the {}, which shifts many values together. {}",
                self.marked.placed, self.not_covered
            )
        } else if self.scale_error > 0.0 {
            format!(
                " For {with} ± includes the error of placing the scale, which shifts them all \
                 together. {}{without}",
                self.not_covered
            )
        } else {
            String::new()
        };
        let given = self.taken_as_given();
        let linked = self.if_tracking_is_off();
        let linked = linked.map_or(String::new(), |text| format!(" {text}"));
        format!(
            "{scale}{linked} Times are taken as exact. Any error in {given} is not included. The \
             uncertainty of a position includes the error of your clicks where it matters, taken \
             as {} px for a followed object. Points followed from one click share it, so \
             distances between them are known better.",
            written(&in_hundredths(self.click_error).to_string())
        )
    }

    /// What the user set, which nothing here can check.
    fn taken_as_given(&self) -> String {
        let is_scaled = !self.marked.is_empty() || self.scale_error > 0.0;
        let length = if is_scaled {
            "the length given for the scale, "
        } else {
            ""
        };
        format!("{length}where you put the zero point or how the axes were turned")
    }
}

/// `a, b and c`.
fn listed(names: &[String], last: &str) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., end] => format!("{} {last} {end}", most.join(", ")),
    }
}
