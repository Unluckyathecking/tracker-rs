//! The axes: where zero is, which way they point, and whether they are on show.

mod line;
#[cfg(test)]
mod tests;

pub use line::Meaning;

use super::Session;
use super::tools::WAIT;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tracker_core::geom::Point;
use tracker_core::measure::is_in_view;

/// The part of the project with [`Look`] in it.
pub const KEY: &str = "axes";

/// How far zero can be outside the picture, in widths and heights of it. A project
/// can hold no more.
const FAR: f64 = 10.0;

const ZERO: &str = "zero point";
const TURN: &str = "direction of the axes";

/// What is on show. Hidden axes count all the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Look {
    pub hidden: bool,
    pub grid: bool,
}

impl Session {
    pub fn axes_look(&self) -> Look {
        self.part(KEY).unwrap_or_default()
    }

    /// Move the zero point of the axes while it is dragged. It stops at the furthest
    /// place that can be saved.
    pub fn move_zero(&mut self, to: Point) {
        let within = |at: f64, side: usize| {
            let side = side as f64;
            at.clamp(-FAR * side, (1.0 + FAR) * side)
        };
        let kept = Point::new(
            within(to.x, self.clip.width),
            within(to.y, self.clip.height),
        );
        if to.is_finite() && self.can_have_zero_at(kept) {
            self.adjust(ZERO, |p| p.calibration.origin = Some(kept));
        }
    }

    /// Put zero at a place that was typed, in pixels from the top left corner.
    pub fn put_zero(&mut self, to: Point) -> Result<(), String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        let near = |at: f64, side: usize| {
            let side = side as f64;
            (-FAR * side..=(1.0 + FAR) * side).contains(&at)
        };
        if !(near(to.x, self.clip.width) && near(to.y, self.clip.height)) {
            return Err("That is too far from the picture. Type a place nearer to it.".into());
        }
        if !self.can_have_zero_at(to) {
            return Err("Nothing can be measured there. Type a place nearer the picture.".into());
        }
        self.edit(ZERO, |p| p.calibration.origin = Some(to));
        Ok(())
    }

    /// Move zero by real distances along the axes as they point now.
    pub fn move_zero_by(&mut self, by: Point) -> Result<(), String> {
        let mapping = self.project().mapping().map_err(|why| why.to_string())?;
        let to = mapping.to_pixel(by);
        // Beyond the horizon of a tilted plane, places come back as others.
        let slip = mapping.to_world(to).distance(by);
        if !to.is_finite() || slip > 1e-6 * by.length() {
            return Err("That is too far from the picture. Type a shorter distance.".into());
        }
        self.put_zero(to)
    }

    /// Let zero be at the first point again.
    pub fn free_zero(&mut self) {
        if self.is_settled() {
            self.edit(ZERO, |p| p.calibration.origin = None);
        }
    }

    /// Places behind the camera of a tilted plane come out as nonsense.
    fn can_have_zero_at(&self, to: Point) -> bool {
        let mapping = self.project().mapping();
        to.is_finite() && mapping.is_ok_and(|mapping| is_in_view(&mapping, to))
    }

    /// Turn the axes while they are dragged, in radians anticlockwise.
    pub fn turn_axes(&mut self, angle: f64) {
        if angle.is_finite() {
            self.adjust(TURN, |p| p.calibration.angle = turned(angle));
        }
    }

    /// Turn the axes to this angle in one step.
    pub fn set_axes_angle(&mut self, angle: f64) -> Result<(), String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        if angle.is_finite() {
            self.edit(TURN, |p| p.calibration.angle = turned(angle));
        }
        Ok(())
    }

    /// Which way in the picture something goes that moves at this angle from level.
    /// One long, with y down.
    pub fn seen_along(&self, angle: f64) -> Point {
        let plain = Point::new(angle.cos(), -angle.sin());
        let Ok(mapping) = self.project().mapping() else {
            return plain;
        };
        let zero = self.project().zero().place;
        let pixel = mapping.to_world(zero + Point::new(1.0, 0.0)).length();
        let way = Point::new(pixel, 0.0).rotated(angle - self.project().calibration.angle);
        let way = mapping.to_pixel(way) - zero;
        let length = way.length();
        if length.is_finite() && length > 0.0 {
            way * (1.0 / length)
        } else {
            plain
        }
    }

    /// The angle at which the x axis goes through a place, given in pixels from zero.
    /// Within `near` pixels of level, upright or the line of known length, that is what
    /// is meant.
    pub fn angle_through(&self, to: Point, near: f64) -> Option<f64> {
        let upright = [0.0, FRAC_PI_2, PI, -FRAC_PI_2];
        let known = self.known_line_angle().map(|line| line.value);
        let along_known = known
            .into_iter()
            .flat_map(|a| upright.map(|b| turned(a + b)));
        let is_near = |angle: &f64| {
            let way = self.seen_along(*angle);
            let (along, off) = (to.x * way.x + to.y * way.y, to.x * way.y - to.y * way.x);
            along > 0.0 && off.abs() < near
        };
        if let Some(angle) = upright.into_iter().chain(along_known).find(is_near) {
            return Some(angle);
        }
        let mapping = self.project().mapping().ok()?;
        let world = mapping.to_world(self.project().zero().place + to);
        let angle = self.project().calibration.angle + world.y.atan2(world.x);
        angle.is_finite().then(|| turned(angle))
    }

    /// Which way is positive, in words.
    pub fn about_directions(&self) -> String {
        let angle = self.project().calibration.angle;
        let way = |angle| in_words(self.seen_along(angle));
        let (x, y) = (way(angle), way(angle + FRAC_PI_2));
        format!(
            "x is positive {x}. y is positive {y}. Anything that moves the other way has a \
             negative velocity."
        )
    }
}

/// The same direction within half a turn of level. An angle that already is stays
/// exactly as it was.
fn turned(angle: f64) -> f64 {
    let angle = angle - TAU * (angle / TAU).round();
    // Half a turn back is half a turn on, and a plain zero has no sign.
    if angle <= -PI {
        angle + TAU
    } else {
        angle + 0.0
    }
}

/// A direction in the picture, where y goes down.
fn in_words(way: Point) -> String {
    /// Less than what the angle is shown to, in degrees.
    const NONE: f64 = 0.05;
    const LITTLE: f64 = 25.0;
    let side = if way.x < 0.0 {
        "to the left"
    } else {
        "to the right"
    };
    let height = if way.y > 0.0 { "downwards" } else { "upwards" };
    let from_level = way.y.abs().atan2(way.x.abs()).to_degrees();
    let (main, other, off) = if from_level <= 45.0 {
        (side, height, from_level)
    } else {
        (height, side, 90.0 - from_level)
    };
    match off {
        _ if off < NONE => main.into(),
        _ if off < LITTLE => format!("{main} and a little {other}"),
        _ => format!("{main} and {other}"),
    }
}
