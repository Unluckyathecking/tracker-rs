//! What the graph shows, ready to draw.

use super::Session;
use super::session::short_unit;
use super::words::{tidy_unit, told_as};
use tracker_core::analysis::{Quantity, Row};
use tracker_core::fit::Fit;
use tracker_core::geom::Measured;
use tracker_core::project::Axis;
use tracker_core::table::{Column, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Position,
    Velocity,
    Acceleration,
}

/// Which part of the motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Along x.
    Across,
    /// Along y.
    Up,
    /// The size of the whole thing, whichever way it points.
    Overall,
}

impl Kind {
    pub const ALL: [Self; 3] = [Self::Position, Self::Velocity, Self::Acceleration];

    pub fn name(self) -> &'static str {
        match self {
            Self::Position => "Position",
            Self::Velocity => "Velocity",
            Self::Acceleration => "Acceleration",
        }
    }

    /// The ways that mean something for it.
    pub fn ways(self) -> &'static [Way] {
        match self {
            Self::Position => &[Way::Across, Way::Up],
            _ => &[Way::Across, Way::Up, Way::Overall],
        }
    }
}

impl From<Axis> for Way {
    fn from(axis: Axis) -> Self {
        match axis {
            Axis::X => Self::Across,
            Axis::Y => Self::Up,
        }
    }
}

impl Way {
    pub fn axis(self) -> Option<Axis> {
        match self {
            Self::Across => Some(Axis::X),
            Self::Up => Some(Axis::Y),
            Self::Overall => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Across => "Across (x)",
            Self::Up => "Up (y)",
            Self::Overall => "Overall",
        }
    }

    /// Up and down, unless the motion is nearly flat. Falling and throwing are what
    /// people film most, and there the height says more.
    pub(super) fn clearest(rows: &[Row]) -> Self {
        const NEARLY_FLAT: f64 = 0.2;
        let spread = |of: fn(&Row) -> f64| {
            let (low, high) = rows
                .iter()
                .map(of)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
                    (low.min(v), high.max(v))
                });
            (high - low).max(0.0)
        };
        let across = spread(|r| r.state.position.x.value);
        let up = spread(|r| r.state.position.y.value);
        if up < NEARLY_FLAT * across {
            Self::Across
        } else {
            Self::Up
        }
    }
}

/// One tracked point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dot {
    pub frame: usize,
    pub time: f64,
    pub value: f64,
    pub sigma: f64,
    /// It then has no `sigma`. The place that is zero has none either, but that one is exact.
    pub is_not_known: bool,
    pub by_hand: bool,
    /// Whether it may be wrong and nobody has looked at it.
    pub to_check: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub dots: Vec<Dot>,
    /// Points along the best-fit curve, where there is one for this quantity.
    pub curve: Vec<[f64; 2]>,
    pub symbol: String,
    pub unit: String,
    /// Such as `Position up, y (m)`.
    pub label: String,
}

fn quantity(kind: Kind, way: Way) -> Quantity {
    match (kind, way) {
        (Kind::Position, Way::Across) => Quantity::X,
        (Kind::Position, _) => Quantity::Y,
        (Kind::Velocity, Way::Across) => Quantity::Vx,
        (Kind::Velocity, Way::Up) => Quantity::Vy,
        (Kind::Velocity, Way::Overall) => Quantity::Speed,
        (Kind::Acceleration, Way::Across) => Quantity::Ax,
        (Kind::Acceleration, Way::Up) => Quantity::Ay,
        (Kind::Acceleration, Way::Overall) => Quantity::Acceleration,
    }
}

fn label(quantity: Quantity, length: &str) -> String {
    let words = match quantity {
        Quantity::X => "Position across, x",
        Quantity::Y => "Position up, y",
        Quantity::Vx => "Velocity across, vx",
        Quantity::Vy => "Velocity up, vy",
        Quantity::Speed => "Speed",
        Quantity::Ax => "Acceleration across, ax",
        Quantity::Ay => "Acceleration up, ay",
        Quantity::Acceleration => "Size of the acceleration",
    };
    format!("{words} ({})", tidy_unit(&quantity.unit(length)))
}

impl Dot {
    /// Ends of its 95 % interval.
    pub fn interval(&self) -> (f64, f64) {
        let half = 1.96 * self.sigma;
        (self.value - half, self.value + half)
    }
}

impl Graph {
    /// A value with its uncertainty and unit.
    pub fn told(&self, dot: &Dot) -> String {
        let value = Measured::new(dot.value, dot.sigma);
        told_as(value, &self.unit, |value| {
            let value = Value::measured(value)?;
            Some(if dot.is_not_known {
                value.not_known()
            } else {
                value
            })
        })
    }
}

/// Such as `Tape 1 (m)`.
fn with_unit(name: &str, unit: &str) -> String {
    if unit.is_empty() {
        name.into()
    } else {
        format!("{name} ({unit})")
    }
}

impl Session {
    pub fn graph(&self) -> Graph {
        match self.drawn_column() {
            Some((name, column)) => self.graph_of(name, column),
            None => self.graph_of_motion(),
        }
    }

    /// A column from a tool. Each of its entries belongs to one row.
    fn graph_of(&self, name: String, column: &Column) -> Graph {
        let rows = self.analysis().rows.iter().enumerate();
        let dots = rows.filter_map(|(k, row)| {
            let value = column.value(k)?;
            Some(Dot {
                frame: row.frame,
                time: row.state.time,
                value: value.value(),
                sigma: value.half().map_or(0.0, |half| half / 1.96),
                is_not_known: value.half().is_none(),
                // Which of the points a tool uses, only the tool knows.
                by_hand: false,
                to_check: false,
            })
        });
        let unit = short_unit(&tidy_unit(&column.unit));
        Graph {
            dots: dots.collect(),
            curve: Vec::new(),
            label: with_unit(&name, &unit),
            symbol: name,
            unit,
        }
    }

    fn graph_of_motion(&self) -> Graph {
        let quantity = quantity(self.kind(), self.way());
        let analysis = self.analysis();
        let dots = analysis
            .rows
            .iter()
            .filter_map(|row| {
                // With the errors that points share, as each is read by itself.
                let Measured { value, sigma } = analysis.value(row, quantity)?;
                Some(Dot {
                    frame: row.frame,
                    time: row.state.time,
                    value,
                    sigma,
                    is_not_known: false,
                    by_hand: row.by_hand,
                    to_check: row.to_check,
                })
            })
            .collect();
        Graph {
            dots,
            curve: self.curve(),
            symbol: quantity.symbol().into(),
            unit: tidy_unit(&quantity.unit(&analysis.unit)),
            label: label(quantity, &analysis.unit),
        }
    }

    /// The best-fit curve, or its slope on a velocity graph, over the stretch that
    /// was fitted.
    fn curve(&self) -> Vec<[f64; 2]> {
        const PIECES: usize = 200;
        let (Some((_, Ok(fit))), Some((from, to))) = (self.fit(), self.fitted_stretch()) else {
            return Vec::new();
        };
        (0..=PIECES)
            .map(|i| from + (to - from) * i as f64 / PIECES as f64)
            .map(|t| [t, derivative(fit, self.kind(), t, 1e-3 * (to - from))])
            .collect()
    }

    /// Times of the first and last point that the curve is fitted to, on the graph.
    pub fn fitted_stretch(&self) -> Option<(f64, f64)> {
        let (from, to) = self
            .curve_chosen()?
            .between
            .unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
        let fitted = |row: &&Row| (from..=to).contains(&row.video_time);
        let rows = &self.analysis().rows;
        let (first, last) = (rows.iter().find(fitted)?, rows.iter().rfind(fitted)?);
        Some((first.state.time, last.state.time))
    }
}

fn derivative(fit: &Fit, kind: Kind, t: f64, h: f64) -> f64 {
    let (before, here, after) = (fit.at(t - h), fit.at(t), fit.at(t + h));
    match kind {
        Kind::Position => here,
        Kind::Velocity => (after - before) / (2.0 * h),
        Kind::Acceleration => (after - 2.0 * here + before) / (h * h),
    }
}
