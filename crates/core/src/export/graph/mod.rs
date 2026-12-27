//! A graph of one column against another, for a report.

mod axis;
mod draw;
mod fitted;
mod lines;
mod marks;
mod motion;
mod picture;
mod png;
mod svg;
mod words;

pub use motion::Subject;
pub use picture::{NamedLine, Part, Picture};
pub use png::{FONT_LICENCE, Pixels, png};
pub use svg::svg;

pub(super) use words::equation;

use crate::fit::{Doubt, FitError};
use crate::project::{Reason, not_checked};
use crate::table::{Table, TableError, Value};
use std::path::Path;
use thiserror::Error;

/// A kind of file that a graph can be saved as.
#[derive(Debug)]
pub struct PictureFormat {
    /// What it is, for a line in a menu.
    pub name: &'static str,
    /// The ending of its files, in small letters. No other format may have it.
    pub ending: &'static str,
    /// The contents of the file, or a sentence that says why there can be none. Names come
    /// from strangers, so none of them may become anything but words in it.
    pub write: fn(&Picture) -> Result<Vec<u8>, String>,
}

/// Every kind of file that a graph can be saved as, the usual one first.
pub static PICTURES: &[PictureFormat] = &[
    PictureFormat {
        name: "PNG picture",
        ending: "png",
        write: png::file,
    },
    PictureFormat {
        name: "SVG drawing",
        ending: "svg",
        write: svg::file,
    },
];

impl PictureFormat {
    /// The format that the ending of a file's name stands for, if there is one.
    pub fn of(path: &Path) -> Option<&'static Self> {
        let ending = path.extension()?;
        let mut all = PICTURES.iter();
        all.find(|format| ending.eq_ignore_ascii_case(format.ending))
    }
}

/// No two have the same ending.
impl PartialEq for PictureFormat {
    fn eq(&self, other: &Self) -> bool {
        self.ending == other.ending
    }
}

impl Eq for PictureFormat {}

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
            _ => format!("Best fit: {}", self.printed()),
        }
    }

    /// The equation as in a book.
    fn printed(&self) -> String {
        equation(self.equation.trim())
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
        "There is too much writing around the graph for a picture. Shorten the title, or save the graph as SVG instead."
    )]
    TooTall,
    #[error(
        "There is too much writing around the graph for this kind of picture. Hide some of the objects, or save the graph as SVG instead."
    )]
    TooMuchToSay,
    #[error(
        "The picture cannot show the character \"{0}\". Remove it, or save the graph as SVG instead."
    )]
    NoSuchLetter(char),
    #[error("The picture could not be made: {0}")]
    Picture(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    x: Value,
    y: Value,
    left_out: bool,
    to_check: bool,
    by_hand: bool,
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

/// What to say beside a graph that shows places nobody has checked, whether or not its
/// line uses them.
pub(super) fn unchecked(table: &Table, graph: &Graph) -> Result<Option<String>, GraphError> {
    let points = points(table, graph)?;
    Ok(about_unchecked(to_check(&points), table.reason(), ""))
}

fn to_check(points: &[Point]) -> usize {
    points.iter().filter(|point| point.to_check).count()
}

/// `of` stands before it, such as `Ball: `.
fn about_unchecked(count: usize, reason: Reason, of: &str) -> Option<String> {
    let lost = match reason {
        Reason::Lost => ", near where the object was lost,",
        Reason::Fast | Reason::LostAndFast | Reason::Slid => "",
    };
    let places = match count {
        0 => return None,
        1 => format!("A place on this graph{lost} has not been checked"),
        n => format!("{n} places on this graph{lost} have not been checked"),
    };
    let told = not_checked(&places, count, reason);
    Some(format!("{}: {of}{told}", reason.label()))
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
                by_hand: false,
            })
        })
        .collect();
    if points.is_empty() {
        return Err(GraphError::NoPoints);
    }
    Ok(points)
}
