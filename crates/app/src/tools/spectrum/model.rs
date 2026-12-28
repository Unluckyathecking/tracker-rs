//! What the tool saves: one line across a spectrum, and the lines of light on it whose
//! wavelengths are known.

use crate::model::Session;
use serde::{Deserialize, Serialize};
use tracker_core::geom::{Measured, Point};
use tracker_core::light::{Channel, Encoding, Line};
use tracker_core::notation::written;

pub const KEY: &str = "spectrum";

/// Known lines of light. No lamp needs more, and their names would hide the picture.
const MOST: usize = 12;

/// Nanometres. A camera sees from about 350 to 1000.
const WAVELENGTHS: std::ops::RangeInclusive<f64> = 200.0..=2000.0;

/// A peak in a picture without noise would otherwise be exact.
const LEAST_ERROR: f64 = 0.001;

const NO_SENSE: &str = "The spectrum in this project makes no sense, so it is not shown.";

/// The line to read along. Brightness is averaged across its width.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strip {
    pub from: Point,
    pub to: Point,
    /// In pixels.
    pub width: f64,
}

impl Strip {
    pub fn line(&self) -> Line {
        let Self { from, to, width } = *self;
        Line { from, to, width }
    }

    fn of(line: Line) -> Self {
        let Line { from, to, width } = line;
        Self { from, to, width }
    }

    /// Which way it runs, in radians.
    pub fn angle(&self) -> f64 {
        let along = self.to - self.from;
        along.y.atan2(along.x)
    }

    /// How far a place on the picture is along the line, and how far beside it, in pixels.
    pub fn reach(&self, at: Point) -> (f64, f64) {
        let (sin, cos) = self.angle().sin_cos();
        let by = at - self.from;
        (by.x * cos + by.y * sin, by.y * cos - by.x * sin)
    }
}

/// Where a line of light crosses the line that is read.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spot {
    pub at: Point,
    /// Which way the line ran when this was marked, in radians. The light is taken to lie
    /// square to it, so the mark still holds when the line is moved or turned.
    pub angle: f64,
    /// Standard error of the place along the line, in pixels.
    pub error: f64,
    /// Which picture it was marked in.
    pub frame: usize,
    /// How wide the line was then, in pixels.
    pub width: f64,
    /// The peak was overexposed, so its middle is unsure.
    pub is_clipped: bool,
}

impl Spot {
    /// Distance from the start of the line to where this light crosses it. `None` if the line
    /// has been turned so far that it no longer does.
    pub fn place(&self, line: &Strip) -> Option<Measured> {
        let ((sin, cos), (sin_now, cos_now)) = (self.angle.sin_cos(), line.angle().sin_cos());
        let turned = cos * cos_now + sin * sin_now;
        let by = self.at - line.from;
        let place = (by.x * cos + by.y * sin) / turned;
        (turned > 0.5).then(|| Measured::new(place, self.error.max(LEAST_ERROR) / turned))
    }

    /// Whether it was marked on what the line crosses now, in this picture.
    pub fn is_here(&self, line: &Strip, frame: usize) -> bool {
        self.frame == frame && self.is_on(line)
    }

    /// Whether what is read here is still what was marked. A line of light may be slanted or
    /// bent, so its place holds only as long as the middle of the line goes through the mark,
    /// and the same stretch of it is averaged.
    pub fn is_as_marked(&self, line: &Strip) -> bool {
        const NEAR: f64 = 0.5;
        line.reach(self.at).1.abs() <= NEAR && (self.width - line.width).abs() <= NEAR
    }

    /// Whether the line still crosses it near where it was marked.
    pub fn is_on(&self, line: &Strip) -> bool {
        line.reach(self.at).1.abs() <= 0.5 * line.width + 1.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Known {
    pub spot: Spot,
    /// Nanometres.
    pub wavelength: f64,
    /// Its standard error, if it was typed with few digits, or is of two lines seen as one.
    pub unsure: f64,
}

impl Known {
    pub fn nanometres(&self) -> Measured {
        Measured::new(self.wavelength, self.unsure)
    }

    /// Short enough for the picture and for the names of buttons.
    pub fn name(&self) -> String {
        let text = format!("{:.2}", self.wavelength);
        let text = text.trim_end_matches('0').trim_end_matches('.');
        written(&format!("{text} nm"))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spectrum {
    pub colour: Channel,
    /// Let the scale bend slightly.
    pub may_bend: bool,
    pub line: Option<Strip>,
    pub known: Vec<Known>,
}

impl Spectrum {
    pub fn of(session: &Session) -> Result<Self, String> {
        let part: Self = session.part(KEY)?;
        let size = picture(session);
        let line = part.line.is_none_or(|line| line.line().is_on_picture(size));
        let (w, h) = (size.0 as f64, size.1 as f64);
        let known = |known: &Known| {
            let Spot {
                at,
                angle,
                error,
                width,
                ..
            } = known.spot;
            (0.0..=w).contains(&at.x)
                && (0.0..=h).contains(&at.y)
                && angle.is_finite()
                && (0.0..=w + h).contains(&error)
                && (1.0..=Line::widest(size)).contains(&width)
                && WAVELENGTHS.contains(&known.wavelength)
                && (0.0..=100.0).contains(&known.unsure)
        };
        let is_right = line
            && part.known.len() <= MOST
            && (part.line.is_some() || part.known.is_empty())
            && part.known.iter().all(known);
        is_right.then_some(part).ok_or_else(|| NO_SENSE.into())
    }

    /// Put the line on the picture. A slip is passed over.
    pub fn draw(session: &mut Session, from: Point, to: Point) -> Result<(), String> {
        let part = Self::of(session)?;
        if !part.known.is_empty() {
            return Err(
                "There is a line already, with known lines on it. Drag its ends to \
                        move it, or delete it first."
                    .into(),
            );
        }
        let width = part.line.map_or(Line::USUAL_WIDTH, |line| line.width);
        let Some(line) = Line::drawn(from, to, width, picture(session)) else {
            return Ok(());
        };
        let line = Some(Strip::of(line));
        session.set_part(KEY, "line across a spectrum", &Self { line, ..part })
    }

    /// While an end or the width is dragged. Call [`Session::settle`] after it. What would
    /// leave nothing of the line changes nothing.
    pub fn move_line(session: &mut Session, to: Strip) -> Result<(), String> {
        let part = Self::of(session)?;
        let Some(line) = Line::drawn(to.from, to.to, to.width, picture(session)) else {
            return Ok(());
        };
        let line = Some(Strip::of(line));
        session.adjust_part(KEY, "moving a line", &Self { line, ..part })
    }

    /// The line, and with it all that is known on it.
    pub fn delete_line(session: &mut Session) -> Result<(), String> {
        let Self { colour, .. } = Self::of(session)?;
        let part = Self {
            colour,
            ..Self::default()
        };
        session.set_part(KEY, "deleting a spectrum", &part)
    }

    pub fn add_known(session: &mut Session, known: Known) -> Result<(), String> {
        let mut part = Self::of(session)?;
        if !WAVELENGTHS.contains(&known.wavelength) {
            let (from, to) = (WAVELENGTHS.start(), WAVELENGTHS.end());
            return Err(format!(
                "A wavelength has to be between {from} and {to} nanometres."
            ));
        }
        if part.known.len() >= MOST {
            return Err("There is no room for more known lines. Delete one first.".into());
        }
        let is_same = |other: &&Known| (other.wavelength - known.wavelength).abs() < 0.005;
        if let Some(other) = part.known.iter().find(is_same) {
            let name = other.name();
            return Err(format!(
                "{name} is marked already. Delete that mark first, or choose another wavelength."
            ));
        }
        if let Some(other) = part.known_at(&known.spot) {
            let name = part.known[other].name();
            return Err(format!(
                "There is a known line at this place already: {name}. Delete that one first."
            ));
        }
        part.known.push(known);
        part.known
            .sort_by(|a, b| a.wavelength.total_cmp(&b.wavelength));
        session.set_part(KEY, "known wavelength", &part)
    }

    /// Which known line is at this place, or so near that nobody could tell them apart.
    pub fn known_at(&self, spot: &Spot) -> Option<usize> {
        let line = self.line?;
        let at = spot.place(&line)?;
        self.known.iter().position(|other| {
            let other = other.spot.place(&line);
            other.is_some_and(|other| {
                (other.value - at.value).abs() < (3.0 * other.sigma.hypot(at.sigma)).max(1.0)
            })
        })
    }

    pub fn delete_known(session: &mut Session, known: &Known) -> Result<(), String> {
        let mut part = Self::of(session)?;
        part.known.retain(|other| other != known);
        session.set_part(KEY, "deleting a known wavelength", &part)
    }

    pub fn look_at(session: &mut Session, colour: Channel) -> Result<(), String> {
        let part = Self::of(session)?;
        session.set_part(KEY, "colour of a spectrum", &Self { colour, ..part })
    }

    pub fn let_bend(session: &mut Session, may_bend: bool) -> Result<(), String> {
        let part = Self::of(session)?;
        session.set_part(KEY, "bend of the scale", &Self { may_bend, ..part })
    }
}

pub fn picture(session: &Session) -> (usize, usize) {
    (session.clip.width, session.clip.height)
}

/// How the colours of the clip are stored, as the window takes them for its picture too.
pub fn encoding(session: &Session) -> Encoding {
    Encoding::usual(session.clip.width, session.clip.height)
}

/// A wavelength as it was typed. The last digit may be rounded, and that is all that is known
/// of how good it is: 656 could be anything from 655.5 to 656.5.
pub fn read_wavelength(text: &str) -> Result<Measured, String> {
    let text = text.trim().trim_end_matches("nm").trim().replace(',', ".");
    let is_plain = !text.is_empty() && text.chars().all(|c| c.is_ascii_digit() || c == '.');
    let value: Option<f64> = text.parse().ok().filter(|_| is_plain);
    let why = "Type the wavelength in nanometres, such as 546.1.";
    let value = value.ok_or_else(|| written(why))?;
    let digits = text.split_once('.').map_or(0, |(_, after)| after.len());
    let half = 0.5 * 10f64.powi(-(digits.min(9) as i32));
    Ok(Measured::new(value, half / 3f64.sqrt()))
}
