//! A table like one a student would export: a ball thrown upwards.

use tracker_core::table::{Column, Table, Value};

pub const ROWS: usize = 12;

/// The first and last points have no speed, one height is missing, and the row
/// at 0.3 s is left out.
pub fn throw() -> Table {
    let time = |row: usize| row as f64 / 10.0;
    let height = |t: f64| 1.2 + 4.9 * t - 9.81 * t * t / 2.0;
    let rows = 0..ROWS;
    let table = Table::new(vec![
        Column::numbers(
            "Time",
            "t",
            "s",
            rows.clone().map(|r| Value::new(time(r), None)),
        ),
        Column::numbers(
            "Height",
            "y",
            "m",
            rows.clone().map(|r| {
                let slip = if r == 3 {
                    0.6
                } else {
                    0.012 * (7.0 * time(r)).sin()
                };
                (r != 5)
                    .then(|| Value::new(height(time(r)) + slip, Some(0.031 + 0.002 * r as f64)))?
            }),
        ),
        Column::numbers(
            "Upward velocity",
            "v",
            "m/s",
            rows.clone().map(|r| {
                (r > 0 && r + 1 < ROWS)
                    .then(|| Value::new(4.9 - 9.81 * time(r) + 1e-9 / 3.0, Some(0.12)))?
            }),
        ),
        Column::text(
            "Note",
            rows.map(|r| match r {
                1 => "=1+1",
                2 => "-5",
                3 => "Hand in the way; Δy ± 2 cm², \"redo\"",
                4 => "@SUM(A1:A3)",
                6 => "a;=2+2,+SUM(A1:A2)",
                7 => "two\nlines\tand a tab",
                _ => "",
            }),
        ),
    ]);
    table.unwrap().with_left_out(3, true).unwrap()
}
