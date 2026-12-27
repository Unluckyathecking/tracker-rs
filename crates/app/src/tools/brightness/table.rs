//! The numbers to take away: columns of the table, and text to paste into a spreadsheet.

use super::follow::Readings;
use super::fringes::Seen;
use super::model::{EXPOSURE, MEANING, Marks, Patch, time};
use crate::model::Session;
use std::fmt::Write;
use tracker_core::light::{Channel, Light, Reading};
use tracker_core::notation::{self, written};
use tracker_core::table::{Column, Value};

/// In the column of a region that has not been read.
const NOT_READ: &str = "not read yet";

/// The mean brightness of each region, beside the points of the object.
pub fn columns(session: &Session, readings: &Readings) -> Vec<Column> {
    let marks = Marks::of(session).unwrap_or_default();
    let column = |region: &Patch| {
        let colour = match marks.colour {
            Channel::Overall => "",
            Channel::Red => ", red",
            Channel::Green => ", green",
            Channel::Blue => ", blue",
        };
        let name = format!(
            "Brightness in {}{colour}",
            region.item().name().to_lowercase()
        );
        let rows = &session.analysis().rows;
        let read: Vec<Option<Reading>> = rows
            .iter()
            .map(|row| readings.in_frame(region, row.frame))
            .collect();
        if read.iter().all(Option::is_none) {
            return Column::text(&name, rows.iter().map(|_| NOT_READ));
        }
        let mean = |reading: &Option<Reading>| {
            reading.and_then(|reading| Value::new(reading.mean.of(marks.colour), None))
        };
        Column::numbers(&name, "", "", read.iter().map(mean)).with_note(&note(&read))
    };
    marks.regions.iter().map(column).collect()
}

fn note(read: &[Option<Reading>]) -> String {
    let count = |is: fn(&Reading) -> bool| read.iter().flatten().filter(|r| is(r)).count();
    let mut note = format!(
        "Brightness: the mean of the region in each frame. {MEANING} It has no ±, as nobody can \
         tell how the camera set its exposure. {EXPOSURE}"
    );
    if count(|reading| reading.clipped > 0) > 0 {
        note += " In some frames part of a region is overexposed, so it was really brighter.";
    }
    if count(|reading| reading.black > 0) > 0 {
        note += " In some frames part of a region is black, where faint light does not show.";
    }
    if read.iter().any(Option::is_none) {
        note += " Frames without a number have not been read.";
    }
    note
}

/// All that was read along a line, with tabs between the columns.
pub fn copy_line(seen: &Seen) -> String {
    let mut text = format!("Distance / {}\t{HEADINGS}\n", seen.unit);
    let places = seen.points(Channel::Overall);
    for (place, point) in places.iter().zip(&seen.profile.points) {
        // It cannot fail for a text.
        let place = written(&place[0].to_string());
        let _ = writeln!(text, "{place}\t{}", cells(point.light));
    }
    text
}

pub fn copy_region(session: &Session, readings: &[(usize, Reading)]) -> String {
    let turn = notation::now().units.turn("s");
    let mut text = format!("Frame\tTime / {}\t{HEADINGS}\n", turn.unit);
    for (frame, reading) in readings {
        let time = written(&turn.value(time(session, *frame)).to_string());
        let _ = writeln!(text, "{frame}\t{time}\t{}", cells(reading.mean));
    }
    text
}

const HEADINGS: &str = "Brightness\tRed\tGreen\tBlue";

fn cells(light: Light) -> String {
    let Light {
        red,
        green,
        blue,
        overall,
    } = light;
    written(&format!("{overall:.2}\t{red:.2}\t{green:.2}\t{blue:.2}"))
}
