//! A graph of one column against another, for a report.

mod axis;
mod draw;
mod fitted;
mod picture;
mod words;

pub use draw::svg;
pub use picture::{FONT_LICENCE, png};

pub(super) use words::equation;

use crate::fit::{Doubt, FitError};
use crate::project::{Reason, not_checked};
use crate::table::{Table, TableError, Value};
use thiserror::Error;

/// What to draw from a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    /// Printed above the graph. May be empty.
    pub title: String,
    /// Which column goes along the bottom.
    pub x: usize,
    /// Which column goes up the side.
    pub y: usize,
    pub best_fit: Option<BestFit>,
}

impl Graph {
    /// Whether its points were worked out and not measured.
    pub(super) fn shows_estimates(&self, table: &Table) -> bool {
        let mut columns = [self.x, self.y].into_iter();
        columns.any(|k| table.columns().get(k).is_some_and(|c| c.is_estimate))
    }
}

/// A line of best fit that has already been worked out. [`BestFit::new`] makes one
/// from a [`Fit`](crate::fit::Fit).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BestFit {
    /// Such as `y = y0 + v t + a t^2 / 2`. It is printed as given, so it has to
    /// hold for the numbers along the bottom of the graph.
    pub equation: String,
    pub values: Vec<FitValue>,
    /// Points along the line, close enough together to look smooth.
    pub curve: Vec<(f64, f64)>,
    /// What to print with it about how far to trust it.
    pub doubts: Vec<Doubt>,
}

impl BestFit {
    /// What the line is called where it is explained.
    pub(super) fn label(&self) -> String {
        match self.equation.trim() {
            "" => "The curve".into(),
            typed => format!("Best fit: {}", equation(typed)),
        }
    }
}

/// One of the numbers a fit found.
#[derive(Clone, Debug, PartialEq)]
pub struct FitValue {
    pub symbol: String,
    pub unit: String,
    pub value: Value,
}

#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum GraphError {
    #[error(transparent)]
    Table(#[from] TableError),
    #[error(transparent)]
    Fit(#[from] FitError),
    #[error("\"{0}\" holds words, so it cannot be drawn. Choose a column of numbers.")]
    NotNumbers(String),
    #[error("There is nothing to draw: no row has a number in both columns.")]
    NoPoints,
    #[error("The best-fit line has a point that is not a number.")]
    BrokenLine,
    #[error("These numbers are too large or too small to draw.")]
    ImpossibleSize,
    #[error("A picture can be from {} to {} pixels wide.", .0, .1)]
    PictureSize(u32, u32),
    #[error(
        "There is too much writing above the graph for a picture. Shorten the title, or save the graph as SVG instead."
    )]
    TooTall,
    #[error(
        "The picture cannot show the character \"{0}\". Remove it, or save the graph as SVG instead."
    )]
    NoSuchLetter(char),
    #[error("The picture could not be made: {0}")]
    Picture(String),
}

struct Point {
    x: Value,
    y: Value,
    left_out: bool,
    to_check: bool,
}

/// Whether there is anything wrong with a graph before it is drawn.
pub(super) fn check(table: &Table, graph: &Graph) -> Result<(), GraphError> {
    points(table, graph)?;
    curve(graph).map(|_| ())
}

/// Points along the line of best fit, if there is one.
fn curve(graph: &Graph) -> Result<&[(f64, f64)], GraphError> {
    let curve = graph.best_fit.as_ref().map_or(&[][..], |fit| &fit.curve);
    match curve.iter().all(|(x, y)| x.is_finite() && y.is_finite()) {
        true => Ok(curve),
        false => Err(GraphError::BrokenLine),
    }
}

/// What to say above a graph that shows places nobody has checked, whether or not its
/// line uses them.
pub(super) fn unchecked(table: &Table, graph: &Graph) -> Result<Option<String>, GraphError> {
    let points = points(table, graph)?;
    let count = points.iter().filter(|point| point.to_check).count();
    let reason = table.reason();
    let lost = match reason {
        Reason::Lost => ", near where the object was lost,",
        Reason::Fast | Reason::LostAndFast | Reason::Slid => "",
    };
    let places = match count {
        0 => return Ok(None),
        1 => format!("A place on this graph{lost} has not been checked"),
        n => format!("{n} places on this graph{lost} have not been checked"),
    };
    let told = not_checked(&places, count, reason);
    Ok(Some(format!("{}: {told}", reason.label())))
}

/// Rows with a number in both columns.
fn points(table: &Table, graph: &Graph) -> Result<Vec<Point>, GraphError> {
    for index in [graph.x, graph.y] {
        let column = table.column(index)?;
        if !column.has_numbers() {
            return Err(GraphError::NotNumbers(column.name.clone()));
        }
    }
    let (x, y) = (table.column(graph.x)?, table.column(graph.y)?);
    let points: Vec<Point> = (0..table.rows())
        .filter_map(|row| {
            Some(Point {
                x: x.value(row)?,
                y: y.value(row)?,
                left_out: table.is_left_out(row),
                to_check: table.is_to_check(row),
            })
        })
        .collect();
    if points.is_empty() {
        return Err(GraphError::NoPoints);
    }
    Ok(points)
}
