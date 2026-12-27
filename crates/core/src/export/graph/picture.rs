//! All that one picture of a graph shows, whatever kind of file it becomes.

use super::marks::Shape;
use super::{FitValue, Graph, GraphError, Point, curve, points, unchecked};
use crate::export::{ESTIMATED, doubts_about, explanations, warnings};
use crate::table::{Column, Decimal, Table, notes_of, superscript, unit_text, with_unit};

/// A graph ready to be drawn on white paper. Make one with [`Picture::of`] or
/// [`Picture::of_motion`], and hand it to a [`PictureFormat`](super::PictureFormat).
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// Printed above the graph. May be empty.
    pub title: String,
    /// Lines from a tool, such as a model of the motion. They are dashed, each in its own
    /// way, and what goes far beyond the points is cut off.
    pub lines: Vec<NamedLine>,
    /// A part of the graph that something was read from.
    pub part: Option<Part>,
    pub(super) across: Side,
    pub(super) up: Side,
    /// Drawn in this order, so the last is on top.
    pub(super) sets: Vec<Set>,
    pub(super) curve: Option<Curve>,
    pub(super) about: About,
    pub(super) decimal: Decimal,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NamedLine {
    pub name: String,
    pub points: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    /// Between two values along the bottom of the graph.
    pub between: (f64, f64),
    /// What it is and what was read from it, such as `Gradient = (1.2 ± 0.1) m s⁻¹`.
    pub readings: Vec<String>,
    /// What to know before trusting that, the most serious first.
    pub warnings: Vec<String>,
}

/// What stands along an axis.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Side {
    /// `y / m`, for the column of a table.
    Column { label: String, unit: String },
    /// `Position up, y (m)`, as the window has it.
    Words { label: String, unit: String },
}

/// Points that belong together, all drawn in the same way.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Set {
    /// Its place in the key. Empty for the only one there is.
    pub name: String,
    pub place: usize,
    pub look: usize,
    pub points: Vec<Point>,
    pub are_estimates: bool,
}

/// A curve that was fitted.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Curve {
    pub label: String,
    pub values: Vec<FitValue>,
    pub points: Vec<(f64, f64)>,
}

/// What to say about the numbers themselves.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct About {
    /// Whether it goes under the graph, as in a report, or above it.
    pub is_below: bool,
    pub warnings: Vec<String>,
    /// What the uncertainties do not cover. It is only said where there are any.
    pub brief: Vec<String>,
    /// Such as that frames are missing. They may be about any of the points.
    pub remarks: Vec<String>,
    pub notes: Vec<String>,
}

impl NamedLine {
    /// Without the places that are not numbers, where it is broken.
    pub(super) fn pieces(&self) -> impl Iterator<Item = &[[f64; 2]]> {
        let is_gap = |at: &[f64; 2]| !at.iter().all(|value| value.is_finite());
        let pieces = self.points.split(is_gap);
        pieces.filter(|piece| !piece.is_empty())
    }
}

impl Picture {
    /// One column of a table against another.
    pub fn of(table: &Table, graph: &Graph, decimal: Decimal) -> Result<Self, GraphError> {
        let line = curve(graph)?;
        let doubts = doubts_about(table, graph);
        let columns = [table.column(graph.x)?, table.column(graph.y)?];
        let mut told = warnings(&doubts);
        told.extend_from_slice(table.warnings_of_objects());
        told.extend(unchecked(table, graph)?);
        let mut notes: Vec<String> = notes_of(columns).into_iter().map(Into::into).collect();
        notes.extend(explanations(&doubts));
        let set = Set {
            name: String::new(),
            place: 0,
            look: 0,
            points: points(table, graph)?,
            are_estimates: graph.shows_estimates(table),
        };
        Ok(Self {
            title: graph.title.clone(),
            lines: Vec::new(),
            part: None,
            across: Side::of(columns[0]),
            up: Side::of(columns[1]),
            sets: vec![set],
            curve: graph.best_fit.as_ref().map(|fit| Curve {
                label: fit.label(),
                values: fit.values.clone(),
                points: line.to_vec(),
            }),
            about: About {
                is_below: false,
                warnings: told,
                brief: vec![table.coverage().brief.clone()],
                remarks: Vec::new(),
                notes,
            },
            decimal,
        })
    }
}

impl Picture {
    /// The object that a curve and a part belong to, if there are others to take it for.
    pub(super) fn name_on_top(&self) -> Option<String> {
        let (last, others) = self.sets.split_last()?;
        (!others.is_empty()).then(|| short(&last.name))
    }
}

const BY_HAND: &str = "Placed by hand";

/// As much of a name as leaves room for others beside it.
fn short(name: &str) -> String {
    const MOST: usize = 40;
    if name.chars().count() <= MOST {
        return name.into();
    }
    let start: String = name.chars().take(MOST - 1).collect();
    format!("{}…", start.trim_end())
}

impl Set {
    /// What the points in this set are, and how each kind is drawn, for the key.
    pub fn kinds(&self) -> Vec<(Shape, String)> {
        let count = |of: fn(&Point) -> bool| self.points.iter().filter(|p| of(p)).count();
        let left_out = count(|p| p.left_out);
        let to_check = count(|p| p.to_check);
        let is_square = self.look == 0;
        let by_hand = count(|p| p.by_hand && !p.to_check);
        let by_hand = if is_square { by_hand } else { 0 };
        let rest = self.points.len() - left_out - to_check - by_hand;
        let mut kinds = Vec::new();
        let mut add = |by_hand, words: &str| {
            kinds.push((Shape::of(self.look, by_hand), words.to_owned()));
        };
        match (self.are_estimates, self.name.as_str()) {
            (true, _) => kinds.push((Shape::Ring, ESTIMATED.to_owned())),
            (_, "") => {
                if rest > 0 || by_hand == 0 {
                    add(false, "Measured");
                }
                if by_hand > 0 {
                    add(true, BY_HAND);
                }
            }
            (_, name) => {
                add(by_hand > 0 && rest == 0, &short(name));
                if by_hand > 0 && rest > 0 {
                    add(true, BY_HAND);
                }
            }
        }
        if to_check > 0 {
            kinds.push((Shape::ToCheck, format!("To check ({to_check})")));
        }
        if left_out > 0 {
            kinds.push((Shape::LeftOut, format!("Left out ({left_out})")));
        }
        kinds
    }

    pub fn shape_of(&self, point: &Point) -> Shape {
        if point.left_out {
            Shape::LeftOut
        } else if point.to_check {
            Shape::ToCheck
        } else if self.are_estimates {
            Shape::Ring
        } else {
            Shape::of(self.look, point.by_hand)
        }
    }
}

impl Side {
    fn of(column: &Column) -> Self {
        Self::Column {
            label: column.label().into(),
            unit: column.unit.clone(),
        }
    }

    /// The numbers along the axis are to be multiplied by ten to this power.
    pub fn heading(&self, power: i32) -> String {
        let (Self::Column { unit, .. } | Self::Words { unit, .. }) = self;
        let unit = match power {
            0 => unit.clone(),
            n => format!("10{} {unit}", superscript(n)),
        };
        match self {
            Self::Column { label, .. } => with_unit(label, &unit),
            Self::Words { label, .. } => format!("{label} ({})", unit_text(&unit)),
        }
    }
}
