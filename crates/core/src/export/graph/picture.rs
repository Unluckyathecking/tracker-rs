//! All that one picture of a graph shows, whatever kind of file it becomes.

use super::axis::Axis;
use super::fitted::turn_all;
use super::marks::Shape;
use super::{FitValue, Graph, GraphError, Point, curve, points, unchecked};
use crate::export::{ESTIMATED, doubts_about, explanations, warnings};
use crate::notation::{self, Notation, Style, Turn, Units};
use crate::table::{Column, Decimal, Table, notes_of, superscript, unit_text, with_unit};
use std::borrow::Cow;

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
    /// Where the axis along the bottom and the one up the side end, for those that do not
    /// show everything. Set them before a curve is added, which is then drawn as finely as
    /// it needs. The picture says how many points are left out.
    pub limits: [Option<[f64; 2]>; 2],
    /// Others below this one, from the top, against the same times.
    pub(super) under: Vec<Self>,
    pub(super) across: Side,
    pub(super) up: Side,
    /// Drawn in this order, so the last is on top.
    pub(super) sets: Vec<Set>,
    /// The object that a curve and a part belong to. Empty if it is the only one.
    pub(super) chosen: String,
    pub(super) curve: Option<Curve>,
    pub(super) about: About,
    /// What was chosen when it was made, as it may be drawn on another thread. Everything
    /// above is still as it was worked out.
    pub(super) notation: Notation,
}

/// What somebody expects of the chosen object, such as from a model. It is drawn dashed, and
/// the key says that nobody fitted it.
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
    /// What there was no room for or is about another graph, so that nothing else says it.
    pub passed_over: Vec<String>,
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
            under: Vec::new(),
            limits: [None; 2],
            across: Side::of(columns[0]),
            up: Side::of(columns[1]),
            sets: vec![set],
            chosen: String::new(),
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
                passed_over: Vec::new(),
                notes,
            },
            notation: chosen_now(decimal),
        })
    }
}

pub(super) fn chosen_now(decimal: Decimal) -> Notation {
    let now = notation::now();
    let style = Style {
        decimal,
        ..now.style
    };
    Notation { style, ..now }
}

impl Picture {
    /// Everything in the units that were chosen, ready to be drawn.
    pub(super) fn shown(&self) -> Cow<'_, Self> {
        let units = self.notation.units;
        if units == Units::default() {
            return Cow::Borrowed(self);
        }
        let mut shown = self.clone();
        let (x, y) = (shown.across.turn(units), shown.up.turn(units));
        for point in shown.sets.iter_mut().flat_map(|set| &mut set.points) {
            (point.x, point.y) = (point.x.turned(&x), point.y.turned(&y));
        }
        for at in shown.lines.iter_mut().flat_map(|line| &mut line.points) {
            *at = [x.value(at[0]), y.value(at[1])];
        }
        if let Some(part) = &mut shown.part {
            part.between = (x.value(part.between.0), x.value(part.between.1));
        }
        if let Some(curve) = &mut shown.curve {
            turn_all(&mut curve.points, &x, &y);
            let values = curve.values.drain(..);
            curve.values = values.map(|value| value.in_units(units)).collect();
        }
        for (ends, turn) in shown.limits.iter_mut().zip([&x, &y]) {
            *ends = ends.map(|ends| ends.map(|end| turn.value(end)));
        }
        let under = shown.under.iter();
        shown.under = under.map(|graph| graph.shown().into_owned()).collect();
        Cow::Owned(shown)
    }

    /// Several graphs of the same motion as one picture, one under the other. The first is at
    /// the top. All have the same times along the bottom, those of the first if it has limits.
    /// `None` if there are none.
    pub fn under_one_another(graphs: impl IntoIterator<Item = Self>) -> Option<Self> {
        let mut graphs = graphs.into_iter();
        let mut first = graphs.next()?;
        let across = first.limits[0];
        first.under.extend(graphs.map(|mut graph| {
            graph.limits[0] = across;
            graph
        }));
        Some(first)
    }

    /// The same with only the points between the ends of the axes, and with a note on how
    /// many those are.
    pub(super) fn in_view(&self, x: &Axis, y: &Axis) -> Self {
        let mut seen = self.clone();
        let is_in = |axis: &Axis, at: f64| (0.0..=1.0).contains(&axis.along(at));
        for set in &mut seen.sets {
            set.points
                .retain(|p| is_in(x, p.x.value()) && is_in(y, p.y.value()));
        }
        let count = |sets: &[Set]| sets.iter().map(|set| set.points.len()).sum::<usize>();
        let (left, all) = (count(&seen.sets), count(&self.sets));
        if seen.sets.len() > 1 {
            // The key would name something that is nowhere to be seen.
            seen.sets.retain(|set| !set.points.is_empty());
        }
        if left < all {
            let note = format!(
                "Note: {left} of {all} points are in view. The others are beyond the ends of \
                 the axes."
            );
            seen.about.warnings.insert(0, note);
        }
        seen
    }
}

const BY_HAND: &str = "Placed by hand";

/// As much of a name as leaves room for others beside it. Names that begin alike often
/// differ at the end.
pub(super) fn short(name: &str) -> String {
    const MOST: usize = 40;
    if name.chars().count() <= MOST {
        return name.into();
    }
    const END: usize = 12;
    let letters: Vec<char> = name.chars().collect();
    let start: String = letters[..MOST - 1 - END].iter().collect();
    let end: String = letters[letters.len() - END..].iter().collect();
    format!("{}…{}", start.trim_end(), end.trim_start())
}

/// What some of the points in a set are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// Those of an object, by its name.
    Own(String),
    ByHand,
    ToCheck(usize),
    LeftOut(usize),
}

impl Kind {
    pub fn words(&self) -> String {
        match self {
            Self::Own(name) => name.clone(),
            Self::ByHand => BY_HAND.into(),
            Self::ToCheck(count) => format!("To check ({count})"),
            Self::LeftOut(count) => format!("Left out ({count})"),
        }
    }

    /// One entry for both, if they are of the same kind. Two objects never are.
    pub fn with(&self, other: &Self) -> Option<Self> {
        match (self, other) {
            (Self::ByHand, Self::ByHand) => Some(Self::ByHand),
            (Self::ToCheck(a), Self::ToCheck(b)) => Some(Self::ToCheck(a + b)),
            (Self::LeftOut(a), Self::LeftOut(b)) => Some(Self::LeftOut(a + b)),
            _ => None,
        }
    }
}

impl Set {
    /// What the points in this set are, and how each kind is drawn, for the key.
    pub fn kinds(&self) -> Vec<(Shape, Kind)> {
        let count = |of: fn(&Point) -> bool| self.points.iter().filter(|p| of(p)).count();
        let left_out = count(|p| p.left_out);
        let to_check = count(|p| p.to_check);
        let is_square = self.look == 0;
        let by_hand = count(|p| p.by_hand && !p.to_check);
        let by_hand = if is_square { by_hand } else { 0 };
        let rest = self.points.len() - left_out - to_check - by_hand;
        let mut kinds = Vec::new();
        let mut add = |by_hand, kind| kinds.push((Shape::of(self.look, by_hand), kind));
        let own = |words: &str| Kind::Own(words.into());
        match (self.are_estimates, self.name.as_str()) {
            (true, _) => kinds.push((Shape::Ring, own(ESTIMATED))),
            (_, "") => {
                if rest > 0 || by_hand == 0 {
                    add(false, own("Measured"));
                }
                if by_hand > 0 {
                    add(true, Kind::ByHand);
                }
            }
            (_, name) => {
                add(by_hand > 0 && rest == 0, own(&short(name)));
                if by_hand > 0 && rest > 0 {
                    add(true, Kind::ByHand);
                }
            }
        }
        if to_check > 0 {
            kinds.push((Shape::ToCheck, Kind::ToCheck(to_check)));
        }
        if left_out > 0 {
            kinds.push((Shape::LeftOut, Kind::LeftOut(left_out)));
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

    /// Take another unit, and say how to turn the numbers along this side.
    fn turn(&mut self, units: Units) -> Turn {
        let (Self::Column { unit, .. } | Self::Words { unit, .. }) = self;
        let turn = units.turn(unit);
        unit.clone_from(&turn.unit);
        turn
    }

    /// Without its unit.
    pub fn name(&self) -> String {
        let (Self::Column { label, .. } | Self::Words { label, .. }) = self;
        label.clone()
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
