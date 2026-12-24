//! From marks in a video to motion in real units.

use crate::calibration::CalibrationError;
use crate::fit::{Datum, Fit, FitError, fit};
use crate::geom::{Cov2, Measured};
use crate::kinematics::{Sample, State, differentiate};
use crate::project::{Axis, FitChoice, Mark, Project};

/// One line of the table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub frame: usize,
    /// Seconds from the start of the video, as the file tells it.
    pub video_time: f64,
    /// Real seconds are in `state.time`, from the first mark.
    pub state: State,
    pub by_hand: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    pub rows: Vec<Row>,
    /// Unit of length.
    pub unit: String,
    /// Things the user should know before trusting the numbers.
    pub notes: Vec<String>,
}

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

    pub fn unit(self, length: &str) -> String {
        match self {
            Self::X | Self::Y => unit(length, 1, 0),
            Self::Vx | Self::Vy | Self::Speed => unit(length, 1, -1),
            Self::Ax | Self::Ay | Self::Acceleration => unit(length, 1, -2),
        }
    }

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

impl Project {
    pub fn analyse(&self) -> Result<Analysis, CalibrationError> {
        let mapping = self.calibration.mapping()?;
        let marks = usable(self);
        let start = marks.first().map_or(0.0, |(_, m)| m.time);
        let samples: Vec<Sample> = marks
            .iter()
            .map(|(_, mark)| Sample {
                time: (mark.time - start) * self.time_scale(),
                position: mapping.to_world(mark.pixel),
                cov: mapping.covariance(mark.pixel, mark.cov),
            })
            .collect();
        let rows = differentiate(&samples, self.window)
            .into_iter()
            .zip(&marks)
            .map(|(state, (frame, mark))| Row {
                frame: *frame,
                video_time: mark.time,
                state,
                by_hand: mark.by_hand,
            })
            .collect();
        Ok(Analysis {
            rows,
            unit: self.calibration.unit().to_owned(),
            notes: notes(self, &marks),
        })
    }
}

/// Marks in time order that land somewhere real, each with an uncertainty.
fn usable(project: &Project) -> Vec<(usize, Mark)> {
    let Ok(mapping) = project.calibration.mapping() else {
        return Vec::new();
    };
    let mut latest = f64::NEG_INFINITY;
    let mut marks: Vec<(usize, Mark)> = project
        .marks
        .iter()
        .filter(|(_, m)| {
            let good = m.time > latest
                && m.time.is_finite()
                && mapping.to_world(m.pixel).is_finite()
                && mapping.covariance(m.pixel, m.cov).sigma_max().is_finite();
            if good {
                latest = m.time;
            }
            good
        })
        .map(|(frame, mark)| (*frame, *mark))
        .collect();
    // Where tracking began has no uncertainty of its own. Give it that of the
    // next tracked point.
    let mut next = Cov2::default();
    for (_, mark) in marks.iter_mut().rev() {
        if mark.cov == Cov2::default() {
            mark.cov = next;
        } else if !mark.by_hand {
            next = mark.cov;
        }
    }
    marks
}

fn notes(project: &Project, marks: &[(usize, Mark)]) -> Vec<String> {
    const RESIZED: f64 = 1.1;
    const LOOSE: f64 = 0.01;
    let mut notes = Vec::new();
    let (Some((first, _)), Some((last, _))) = (marks.first(), marks.last()) else {
        return notes;
    };
    if project.calibration.scale.is_none() {
        notes.push("No scale is set, so lengths are in pixels.".into());
    }
    let missing = last - first + 1 - marks.len();
    if missing > 0 {
        let s = if missing == 1 { "" } else { "s" };
        notes.push(format!(
            "{missing} frame{s} between the first and last point have no position."
        ));
    }
    let radii = marks
        .iter()
        .filter(|(_, m)| !m.by_hand)
        .map(|(_, m)| m.radius);
    let (small, big) = radii.fold((f64::INFINITY, 0.0f64), |(a, b), r| (a.min(r), b.max(r)));
    if big > RESIZED * small {
        notes.push(format!(
            "The object's size changed by {:.0} %. If it moved towards or away from the camera, lengths are wrong by about as much.",
            100.0 * (big / small - 1.0)
        ));
    }
    let scale = project.calibration.scale_uncertainty();
    if scale > LOOSE {
        notes.push(format!(
            "The scale is short in the picture, so every length could be out by {:.1} %. Use something longer if you can.",
            196.0 * scale
        ));
    }
    notes
}

impl Analysis {
    pub fn fit(&self, choice: FitChoice) -> Result<Fit, FitError> {
        let (from, to) = choice.between.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
        let data: Vec<Datum> = self
            .rows
            .iter()
            .filter(|row| (from..=to).contains(&row.state.time))
            .map(|row| {
                let m = match choice.axis {
                    Axis::X => row.state.position.x,
                    Axis::Y => row.state.position.y,
                };
                Datum {
                    time: row.state.time,
                    value: m.value,
                    sigma: m.sigma,
                }
            })
            .collect();
        fit(choice.model, &data)
    }

    /// A table for a spreadsheet. Columns ending in `95%` are the half widths of
    /// 95 % intervals.
    pub fn csv(&self) -> String {
        let mut text = String::from("frame,video time (s),t (s)");
        for q in Quantity::ALL {
            let (symbol, unit) = (q.symbol(), q.unit(&self.unit));
            text += &format!(
                ",{},{}",
                quoted(&format!("{symbol} ({unit})")),
                quoted(&format!("{symbol} 95% ({unit})"))
            );
        }
        text += ",placed by hand\n";
        for row in &self.rows {
            text += &format!("{},{},{}", row.frame, row.video_time, row.state.time);
            for q in Quantity::ALL {
                match q.of(&row.state) {
                    Some(m) => text += &format!(",{},{}", m.value, 1.96 * m.sigma),
                    None => text += ",,",
                }
            }
            text += if row.by_hand { ",yes\n" } else { ",no\n" };
        }
        text
    }
}

fn quoted(field: &str) -> String {
    if field.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", field.replace('"', "\"\""))
    } else {
        field.to_owned()
    }
}

/// A value with its 95 % interval, to the digits the interval deserves.
pub fn worded(m: Measured) -> String {
    let half = 1.96 * m.sigma;
    if !(half.is_finite() && half > 0.0 && m.value.is_finite()) {
        return format!("{:.4}", m.value);
    }
    let digits = (1.0 - half.log10().floor()).clamp(0.0, 9.0) as usize;
    format!("{:.digits$} ± {half:.digits$}", m.value)
}
