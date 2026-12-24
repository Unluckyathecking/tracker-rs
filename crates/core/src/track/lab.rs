//! Throwaway switches and readings.
use crate::geom::Point;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, Default)]
pub struct Switches {
    pub no_careful: bool,
    pub no_renew: bool,
    pub truth: Option<Point>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Said {
    /// Uncertainty in the worst direction, with misfits taken as linked over 3 pixels
    /// and over a 4th, 8th and 16th of the way round.
    pub own: f64,
    pub sectors: [f64; 3],
    pub gain: f64,
    pub misfit: f64,
    pub steps: f64,
}

/// What the last search saw: score and best rival, for the first and the recent view.
#[derive(Clone, Copy, Debug, Default)]
pub struct Search {
    pub anchor: (f64, f64),
    pub recent: (f64, f64),
    pub by_recent: bool,
}

thread_local! {
    pub static SWITCHES: Cell<Switches> = Cell::default();
    pub static SEARCH: Cell<Search> = Cell::default();
    pub static LAST: Cell<(Said, f64)> = Cell::default();
    pub static FIND: Cell<(f64, f64)> = Cell::default();
}
