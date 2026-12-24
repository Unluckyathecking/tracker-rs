//! What the graph shows, ready to draw.

use super::Session;
use super::words::tidy_unit;
use tracker_core::analysis::{Quantity, Row};
use tracker_core::fit::Fit;
use tracker_core::geom::Measured;
use tracker_core::project::Axis;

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
    pub by_hand: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub dots: Vec<Dot>,
    /// Where the object may have been in gaps. They are no measurements.
    pub estimates: Vec<Dot>,
    /// Times of the points before and after each gap.
    pub gaps: Vec<(f64, f64)>,
    /// Times of the points before and after each bounce.
    pub bounces: Vec<(f64, f64)>,
    /// Points along the best-fit curve, where there is one for this quantity.
    pub curve: Vec<[f64; 2]>,
    pub symbol: &'static str,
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

impl Session {
    pub fn graph(&self) -> Graph {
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
                    by_hand: row.by_hand,
                })
            })
            .collect();
        let estimates = self.estimates().filter_map(|estimate| {
            let Measured { value, sigma } = analysis.estimated(estimate, quantity)?;
            Some(Dot {
                frame: estimate.frame,
                time: estimate.time(),
                value,
                sigma,
                by_hand: false,
            })
        });
        Graph {
            dots,
            estimates: estimates.collect(),
            gaps: self.gap_times(),
            bounces: self.bounce_times(),
            curve: self.curve(),
            symbol: quantity.symbol(),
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
