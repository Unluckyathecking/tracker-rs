//! What the protractor saves and works out.

use crate::model::{Session, told};
use serde::{Deserialize, Serialize};
use tracker_core::geom::{Measured, Point};
use tracker_core::measure::{Place, Ruler};
use tracker_core::table::{Column, Tilt, Value};

pub const KEY: &str = "protractor";

/// More would hide the picture.
const MOST: usize = 50;

/// Two places nearer to each other than this, in pixels, are a slip.
const SHORTEST: f64 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Angle {
    /// Kept when another is deleted, as it may be written down somewhere.
    pub number: u32,
    pub corner: Point,
    /// The far ends of the two arms.
    pub ends: [Point; 2],
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Angles {
    pub all: Vec<Angle>,
}

impl Angle {
    pub fn name(&self) -> String {
        format!("Angle {}", self.number)
    }

    fn places(&self) -> [Point; 3] {
        [self.corner, self.ends[0], self.ends[1]]
    }
}

impl Angles {
    pub fn of(session: &Session) -> Result<Self, String> {
        let angles: Self = session.part(KEY)?;
        let (w, h) = (session.clip.width as f64, session.clip.height as f64);
        let inside = |p: Point| (0.0..=w).contains(&p.x) && (0.0..=h).contains(&p.y);
        let is_right = |(k, angle): (usize, &Angle)| {
            let before = k.checked_sub(1).map_or(0, |k| angles.all[k].number);
            angle.number > before && angle.places().into_iter().all(inside)
        };
        if angles.all.len() <= MOST && angles.all.iter().enumerate().all(is_right) {
            Ok(angles)
        } else {
            Err("The angles in this project make no sense, so they are not shown.".into())
        }
    }

    fn save(&self, session: &mut Session, label: &'static str) -> Result<(), String> {
        session.set_part(KEY, label, self)
    }

    /// Put another angle on the picture. The places are from [`next_place`].
    pub fn add(session: &mut Session, corner: Point, ends: [Point; 2]) -> Result<(), String> {
        let mut angles = Self::of(session)?;
        let last = angles.all.last().map_or(0, |angle| angle.number);
        let number = last.checked_add(1).filter(|_| angles.all.len() < MOST);
        let number = number.ok_or("There is no room for more angles. Delete one first.")?;
        angles.all.push(Angle {
            number,
            corner: on_picture(session, corner),
            ends: ends.map(|end| on_picture(session, end)),
        });
        angles.save(session, "protractor")
    }

    pub fn delete(session: &mut Session, number: u32) -> Result<(), String> {
        let mut angles = Self::of(session)?;
        angles.all.retain(|angle| angle.number != number);
        angles.save(session, "deleting an angle")
    }

    /// While a corner or an end is dragged. Call [`Session::settle`] after it.
    pub fn change(session: &mut Session, changed: Angle) -> Result<(), String> {
        let mut angles = Self::of(session)?;
        for angle in &mut angles.all {
            if angle.number == changed.number {
                angle.corner = on_picture(session, changed.corner);
                angle.ends = changed.ends.map(|end| on_picture(session, end));
            }
        }
        session.adjust_part(KEY, "moving an angle", &angles)
    }
}

/// A place at the very edge of the screen's picture can be a hair outside.
fn on_picture(session: &Session, at: Point) -> Point {
    let (w, h) = (session.clip.width as f64, session.clip.height as f64);
    Point::new(at.x.clamp(0.0, w), at.y.clamp(0.0, h))
}

/// The place to add to those of an angle that is not finished. None if there is one
/// already, as after a double click.
pub fn next_place(session: &Session, placed: &[Point], at: Point) -> Option<Point> {
    let at = on_picture(session, at);
    let is_new = placed.iter().all(|other| other.distance(at) >= SHORTEST);
    is_new.then_some(at)
}

/// The smaller of the two angles between the arms, in degrees, or why nobody can say.
pub fn size(session: &Session, angle: &Angle) -> Result<Measured, String> {
    let ruler = Ruler::new(session.project()).map_err(|why| why.to_string())?;
    let click = session.project().calibration.click_error();
    let [corner, first, second] = angle.places().map(|at| Place::click(at, click));
    let turn = ruler.protractor(corner, first, second);
    let turn = turn.map_err(|why| why.to_string())?.measured();
    // Which arm was placed first does not matter. Taking the sign away brings the value
    // no further from the true one, so the uncertainty still holds.
    let size = Measured::new(turn.value.abs().to_degrees(), turn.sigma.to_degrees());
    if 1.96 * size.sigma < 90.0 {
        Ok(size)
    } else {
        Err("The scale is not known well enough here to give this angle.".into())
    }
}

/// The angle as text, or why there is none.
pub fn reading(session: &Session, angle: &Angle) -> String {
    size(session, angle).map_or_else(|why| why, |size| told(size, "") + "°")
}

/// Whether this is the angle of the real thing, or only of its picture.
pub fn about_camera(session: &Session) -> &'static str {
    match session.analysis().coverage().tilt {
        Tilt::NotCorrected | Tilt::Steadied { .. } => {
            "These are the real angles only if the camera faced the arms squarely. This tool \
             cannot tell if it did."
        }
        Tilt::Corrected => {
            "The rectangle corrects a tilted camera, so these are the real angles for arms \
             that lie flat in its plane. This tool cannot tell if they do."
        }
        Tilt::AlongRuler => {
            "The marks correct a tilt along the ruler only. If the camera was turned to one \
             side of the ruler, these are not the real angles. This tool cannot tell if it was."
        }
    }
}

/// What the uncertainty covers and what it does not.
pub fn about_uncertainty(session: &Session) -> String {
    let about = about_tilt(session);
    if session.project().calibration.edge.is_empty() {
        return about.into();
    }
    about.replace(
        "a lens that bends the picture",
        "a lens that one straight edge cannot correct",
    )
}

fn about_tilt(session: &Session) -> &'static str {
    match session.analysis().coverage().tilt {
        Tilt::NotCorrected | Tilt::Steadied { .. } => {
            "± allows for small errors in placing the corner and the ends. It does not cover a \
             tilted camera, an arm that points towards the camera or away from it, or a lens \
             that bends the picture."
        }
        Tilt::Corrected => {
            "± allows for small errors in placing the corner, the ends and the rectangle. It \
             does not cover wrong sides typed for the rectangle, an arm that points out of its \
             plane, or a lens that bends the picture."
        }
        Tilt::AlongRuler => {
            "± allows for small errors in placing the corner, the ends and the marks. It does \
             not cover a camera turned to one side, an arm that points towards the camera or \
             away from it, or arms far from the ruler."
        }
    }
}

/// The same angle in every row, as it does not move.
pub fn columns(session: &Session) -> Vec<Column> {
    let rows = session.analysis().rows.len();
    let angles = Angles::of(session).unwrap_or_default();
    let (camera, uncertainty) = (about_camera(session), about_uncertainty(session));
    let note = format!("Protractor: {camera} {uncertainty}");
    let column = |angle: &Angle| {
        let size = size(session, angle).ok().and_then(Value::measured);
        let sizes = std::iter::repeat_n(size, rows);
        Column::numbers(&angle.name(), "", "°", sizes).with_note(&note)
    };
    angles.all.iter().map(column).collect()
}

#[cfg(test)]
mod tests;
