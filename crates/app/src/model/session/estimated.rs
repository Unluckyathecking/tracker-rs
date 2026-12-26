//! Places that a tool worked out for frames in which nothing was measured, as the saved
//! table has them. Nothing that measures, fits or counts sees any of this.

use super::Session;
use std::collections::{BTreeMap, BTreeSet};
use tracker_core::geom::Measured;
use tracker_core::table::{Column, Table, Value};

/// Said beside each of them in a saved table.
const LABEL: &str = "Estimated, not measured";

/// One of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimated {
    pub frame: usize,
    /// Seconds from the start of the video.
    pub video_time: f64,
    /// Real seconds, as in the table.
    pub time: f64,
    pub x: Measured,
    pub y: Measured,
    /// Whether it may be far out.
    pub is_guess: bool,
}

/// What one tool worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Estimates {
    pub points: Vec<Estimated>,
    /// What to know before using them. Every file made from the table has it. Begin it
    /// with the name of the tool.
    pub note: String,
}

impl Session {
    pub fn set_estimates(&mut self, estimates: Vec<Estimates>) {
        self.tools.estimates = estimates;
    }

    /// Add a row for each estimate. Its place is in columns of its own and never in those
    /// for x and y, so that no average or line made in a spreadsheet takes it for a point.
    pub(super) fn with_estimates(&self, table: Table) -> Table {
        let frame_of = |table: &Table, row: usize| Some(table.columns()[0].value(row)?.value());
        let there = (0..table.rows()).filter_map(|row| Some(frame_of(&table, row)? as usize));
        let there: BTreeSet<usize> = there.collect();
        let points = self.tools.estimates.iter().flat_map(|e| &e.points);
        let points = points.filter(|point| !there.contains(&point.frame));
        let points: BTreeMap<usize, Estimated> = points.map(|p| (p.frame, *p)).collect();
        if points.is_empty() {
            return table;
        }
        let starts = points.values().map(|point| {
            let start = [point.frame as f64, point.video_time, point.time];
            start.map(|n| Value::new(n, None)).to_vec()
        });
        let table = table.with_blank_rows(&starts.collect::<Vec<_>>());
        let of_row = |row| points.get(&(frame_of(&table, row)? as usize));
        let of_rows: Vec<Option<&Estimated>> = (0..table.rows()).map(of_row).collect();
        let notes = self.tools.estimates.iter().map(|e| e.note.as_str());
        let note = notes.collect::<Vec<_>>().join(" ");
        let unit = &self.analysis().unit;
        let column = |name: &str, of: fn(&Estimated) -> Measured| {
            let values = of_rows.iter().map(|point| Value::measured(of((*point)?)));
            let column = Column::numbers(name, "", unit, values);
            column.with_note(&note).of_estimates()
        };
        let label = of_rows.iter().map(|point| match point {
            Some(point) if point.is_guess => "yes, only a guess",
            Some(_) => "yes",
            None => "",
        });
        let columns = [
            column("Estimated x", |point| point.x),
            column("Estimated y", |point| point.y),
            Column::text(LABEL, label),
        ];
        columns.into_iter().fold(table, |table, column| {
            let wider = table.with_column(column);
            wider.expect("the column has an entry for each row")
        })
    }
}
