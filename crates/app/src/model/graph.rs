//! What the graph shows, ready to draw.

use super::words::tidy_unit;
use super::{Listed, Session};
use tracker_core::analysis::{Analysis, Quantity, Row};
use tracker_core::fit::Fit;
use tracker_core::geom::Measured;
use tracker_core::notation;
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

    /// The least that says it, for a button in a narrow line.
    pub fn short_name(self) -> &'static str {
        match self {
            Self::Acceleration => "Accel.",
            _ => self.name(),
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

    /// The least that says it, for a button in a narrow line.
    pub fn short_name(self) -> &'static str {
        match self {
            Self::Across => "x",
            Self::Up => "y",
            Self::Overall => "Total",
        }
    }

    pub(super) fn clearest<'a>(objects: impl Iterator<Item = &'a [Row]> + Clone) -> Self {
        match Quantity::clearest(objects) {
            Quantity::X => Self::Across,
            _ => Self::Up,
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
    /// Whether it may be wrong and nobody has looked at it.
    pub to_check: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    pub dots: Vec<Dot>,
    /// Points along the best-fit curve, where there is one for this quantity.
    pub curve: Vec<[f64; 2]>,
    pub symbol: &'static str,
    /// Such as `Position up, y`.
    pub name: &'static str,
    /// As it is worked out. What is shown may be in another one.
    pub unit: String,
    /// Such as `Position up, y (m)`.
    pub label: String,
}

/// What the analysis calls it.
pub fn quantity(kind: Kind, way: Way) -> Quantity {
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
    let words = quantity.on_axis();
    let unit = notation::now().units.turn(&quantity.unit(length)).unit;
    format!("{words} ({})", tidy_unit(&unit))
}

fn dots(analysis: &Analysis, quantity: Quantity) -> Vec<Dot> {
    let rows = analysis.rows.iter();
    let dots = rows.filter_map(|row| {
        // With the errors that points share, as each is read by itself.
        let Measured { value, sigma } = analysis.value(row, quantity)?;
        Some(Dot {
            frame: row.frame,
            time: row.state.time,
            value,
            sigma,
            by_hand: row.by_hand,
            to_check: row.to_check,
        })
    });
    dots.collect()
}

impl Dot {
    /// Ends of its 95 % interval.
    pub fn interval(&self) -> (f64, f64) {
        let half = 1.96 * self.sigma;
        (self.value - half, self.value + half)
    }
}

impl Graph {
    /// The frame of the point nearest to a time.
    pub fn nearest(&self, time: f64) -> Option<usize> {
        let away = |t: f64| (t - time).abs();
        let nearest = |a: &&Dot, b: &&Dot| away(a.time).total_cmp(&away(b.time));
        Some(self.dots.iter().min_by(nearest)?.frame)
    }

    /// The frame this many points on, or the last there is.
    pub fn along(&self, frame: usize, by: isize) -> Option<usize> {
        let at = self.dots.iter().position(|dot| dot.frame == frame)?;
        let to = at.saturating_add_signed(by).min(self.dots.len() - 1);
        Some(self.dots[to].frame)
    }

    /// When the point in this frame is.
    pub fn time_of(&self, frame: usize) -> Option<f64> {
        let dot = self.dots.iter().find(|dot| dot.frame == frame)?;
        Some(dot.time)
    }
}

impl Session {
    pub fn graph(&self) -> Graph {
        Graph {
            curve: self.curve(),
            ..self.graph_of(self.kind(), self.way())
        }
    }

    /// The points of any graph. A curve is only on the one that was chosen.
    pub fn graph_of(&self, kind: Kind, way: Way) -> Graph {
        let quantity = quantity(kind, way);
        let analysis = self.analysis();
        Graph {
            dots: dots(analysis, quantity),
            curve: Vec::new(),
            symbol: quantity.symbol(),
            name: quantity.on_axis(),
            unit: tidy_unit(&quantity.unit(&analysis.unit)),
            label: label(quantity, &analysis.unit),
        }
    }

    /// The same quantity of the other objects that are not hidden.
    pub fn other_dots(&self) -> Vec<(&Listed, Vec<Dot>)> {
        self.other_dots_of(self.kind(), self.way())
    }

    pub fn other_dots_of(&self, kind: Kind, way: Way) -> Vec<(&Listed, Vec<Dot>)> {
        let quantity = quantity(kind, way);
        let others = self
            .other_analyses()
            .filter(|(object, _)| !object.is_hidden);
        others
            .map(|(object, analysis)| (object, dots(analysis, quantity)))
            .collect()
    }

    /// The best-fit curve, or its slope on a velocity graph, over the stretch that
    /// was fitted.
    fn curve(&self) -> Vec<[f64; 2]> {
        const PIECES: usize = 200;
        let (Some((_, Ok(fit))), Some((from, to))) = (self.fit(), self.fitted_stretch()) else {
            return Vec::new();
        };
        let pieces = |from: f64, to: f64| {
            (0..=PIECES).map(move |i| from + (to - from) * i as f64 / PIECES as f64)
        };
        let mut times: Vec<f64> = pieces(from, to).collect();
        if let Some([low, high]) = self.limits().x {
            // Or it would have corners from close by.
            let seen = (low.max(from), high.min(to));
            if seen.0 < seen.1 {
                times.extend(pieces(seen.0, seen.1));
                times.sort_by(f64::total_cmp);
                times.dedup();
            }
        }
        let times = times.into_iter();
        times
            .map(|t| [t, derivative(fit, self.kind(), t, 1e-3 * (to - from))])
            .collect()
    }

    /// Times of the first and last point that the curve is fitted to, on the graph.
    pub fn fitted_stretch(&self) -> Option<(f64, f64)> {
        self.analysis().fitted_between(self.curve_chosen()?)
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
