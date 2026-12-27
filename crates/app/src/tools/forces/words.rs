//! What the force diagram says.

use super::plane::{SHORT, Shown, View, reach};
use super::sum::Sum;
use crate::model::{Session, tidy_unit, told};
use tracker_core::geom::{Measured, Point};
use tracker_core::table::Tilt;

pub const DIRECTIONS: &str = "Directions go anticlockwise from the x axis: 0° is along x, and 90° \
    is along y. If you turn the axes, the arrows stay where they are and their directions change.";

/// A number, its ± and its unit stay on one line.
fn tied(text: &str) -> String {
    text.replace(' ', "\u{a0}")
}

/// With a ± only if there is one. Without, four figures are enough for any drawing.
fn number(value: Measured, unit: &str) -> String {
    let short = |value: f64| format!("{value:.3e}").parse().unwrap_or(value);
    match value.sigma > 0.0 {
        true => told(value, unit),
        false => told(Measured::new(short(value.value), 0.0), unit),
    }
}

fn degrees(angle: Measured) -> String {
    match angle.sigma > 0.0 {
        true => told(angle, "") + "°",
        // Without the last digits of the sum of two typed numbers.
        false => {
            let tenths = (angle.value * 10.0).round() / 10.0;
            told(Measured::new(tenths.rem_euclid(360.0), 0.0), "") + "°"
        }
    }
}

pub fn size(sum: &Sum, unit: &str) -> String {
    let size = tied(&number(sum.size, &tidy_unit(unit)));
    match sum.direction {
        Some(angle) => format!("Sum: {size} at {}", tied(&degrees(angle))),
        None => format!("Sum: {size}"),
    }
}

pub fn parts(sum: &Sum, unit: &str) -> String {
    let [x, y] = sum.parts.map(|part| tied(&number(part, &tidy_unit(unit))));
    format!("Along x: {x}\nAlong y: {y}")
}

/// Why the sum has no direction, or what its ± leaves out.
pub fn about_sum(view: &View, sum: &Sum) -> Option<String> {
    if sum.direction.is_none() {
        return Some(match sum.size.sigma > 0.0 {
            true => "Within their ± these forces could balance, so the sum has no direction \
                     that can be told."
                .into(),
            false => "These forces balance.".into(),
        });
    }
    let without = view.shown.iter().filter(|one| one.force.half.is_none());
    let without: Vec<&str> = without.map(|one| one.force.name.as_str()).collect();
    if sum.size.sigma == 0.0 && sum.parts.iter().all(|part| part.sigma == 0.0) {
        return None;
    }
    const EXACT: &str = "The ± of the sum comes from every ± that you typed. It takes all \
                         directions as exact";
    Some(match &without[..] {
        [] => format!("{EXACT}."),
        [name] => format!("{EXACT}, and the size of {name} too."),
        [.., last] => {
            let others = without[..without.len() - 1].join(", ");
            format!("{EXACT}, and the sizes of {others} and {last} too.")
        }
    })
}

/// Why there is no arrow, or not all of it.
pub fn remark(session: &Session, one: &Shown) -> Option<&'static str> {
    let is_outside = |at: &Point| super::model::on_picture(session, *at) != *at;
    match &one.way {
        None => Some(
            "It cannot be drawn, as it would reach where the picture shows nothing of the flat \
             surface of the rectangle. Make the arrows shorter.",
        ),
        Some(way) if reach(way) < SHORT => {
            Some("Its arrow is too short to see. Make the arrows longer.")
        }
        Some(way) if way.last().is_some_and(is_outside) => {
            Some("Its arrow goes out of the picture. Make the arrows shorter.")
        }
        Some(_) => None,
    }
}

/// How long 1 of the unit is drawn.
pub fn scale(session: &Session, view: &View) -> String {
    let unit = view.shown.first().map_or("N", |one| &one.force.unit);
    let is_mixed = view.shown.iter().any(|one| one.force.unit != unit);
    let one = match is_mixed {
        true => "1 of each unit".to_owned(),
        false => tied(&format!("1 {}", tidy_unit(unit))),
    };
    let pixels = tied(&number(Measured::new(view.length, 0.0), "px"));
    let calibration = &session.project().calibration;
    let Some(Ok(plane)) = view.plane.as_ref().filter(|_| calibration.scale.is_some()) else {
        return format!("{one} is drawn {pixels} long.");
    };
    // To the rule in the picture it may well be no round number.
    let long = Measured::new(view.length * plane.pixel, 0.0);
    let long = format!("{:.1e}", long.value).parse().unwrap_or(long.value);
    let long = tied(&told(Measured::new(long, 0.0), calibration.unit()));
    match calibration.has_rectangle() {
        // A length on a slant is not as many pixels everywhere.
        true => format!(
            "{one} is drawn {pixels} long at the start, about {long} on the surface of the \
             rectangle."
        ),
        false => format!("{one} is drawn {pixels} long, about {long} in the video."),
    }
}

/// Whether these are the directions of the real forces, or only of a picture of them.
pub fn about_camera(session: &Session) -> &'static str {
    match session.analysis().coverage().tilt {
        Tilt::NotCorrected => {
            "The directions are the real ones only if the camera faced the forces squarely. \
             This tool cannot tell if it did."
        }
        Tilt::Corrected => {
            "The arrows lie flat in the surface of the rectangle, as the camera saw it, so \
             they can look longer one way than another."
        }
        Tilt::AlongRuler => {
            "The marks correct a tilt along the ruler only. If the camera was turned to one \
             side of the ruler, the directions are not the real ones."
        }
    }
}

/// Where else there are forces, as nobody would look for them there.
pub fn elsewhere(count: usize) -> String {
    match count {
        1 => "1 force is in another frame only.".into(),
        n => format!("{n} forces are in other frames only."),
    }
}
