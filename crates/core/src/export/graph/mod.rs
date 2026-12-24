//! A graph of one column against another, for a report.

mod axis;
mod draw;
mod fitted;
mod picture;
mod words;

pub use draw::svg;
pub use picture::{FONT_LICENCE, png};

use crate::fit::FitError;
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
            })
        })
        .collect();
    if points.is_empty() {
        return Err(GraphError::NoPoints);
    }
    Ok(points)
}
