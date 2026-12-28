//! Axes, speed of filming, and what the graph shows.

use super::stack::turn_fits;
use super::{End, Session};
use crate::model::graph::{Kind, Way};
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::{FitChoice, Project};

/// Frames a second that a project can be saved with.
const RATES: std::ops::RangeInclusive<f64> = 1e-9..=1e18;

/// How near to level or upright is taken to mean just that, in radians.
const NEARLY: f64 = 0.04;

impl Session {
    /// Move the zero point of the axes.
    pub fn move_zero(&mut self, to: Point) {
        let to = self.inside(to);
        self.adjust("zero point", |p| p.calibration.origin = Some(to));
    }

    /// Turn the axes, in radians anticlockwise.
    pub fn turn_axes(&mut self, angle: f64) {
        if angle.is_finite() {
            self.adjust("direction of the axes", |p| p.calibration.angle = angle);
        }
    }

    /// Turn the axes so that x points at this place in the picture. `snaps` is whether nearly
    /// level means level. In a tilted view that is along the bottom of the rectangle.
    pub fn point_axes_at(&mut self, to: Point, snaps: bool) {
        let project = self.project();
        let Some((zero, _, _)) = self.axes_in(self.frame) else {
            return;
        };
        let way = to - zero;
        // A camera that moved does not matter within one frame.
        let there = self.bare(&project.calibration, zero).mapping().ok();
        let Some(mapping) = there.filter(|_| way.length() > 0.0) else {
            return;
        };
        let step = zero + way * (1.0 / way.length());
        let way = mapping.to_world(step) - mapping.to_world(zero);
        let angle = project.calibration.angle + way.y.atan2(way.x);
        let quarter = std::f64::consts::FRAC_PI_2;
        let nearest = (angle / quarter).round() * quarter;
        let is_meant = snaps && (angle - nearest).abs() < NEARLY;
        let angle = if is_meant { nearest } else { angle };
        // Within half a turn either way.
        self.turn_axes(angle.sin().atan2(angle.cos()));
    }

    pub fn set_window(&mut self, window: usize) {
        self.adjust("smoothing", |p| p.window = window);
    }

    /// Frames a second when filmed, for a clip that plays in slow motion. A rate that
    /// makes no sense changes nothing.
    pub fn set_filmed_at(&mut self, rate: Option<f64>) {
        if rate.is_none_or(|r| RATES.contains(&r)) {
            self.adjust("filming speed", |p| p.filmed_at = rate);
        }
    }

    /// What to say of a filming speed that is more likely a slip than meant. It is used all
    /// the same.
    pub fn speed_doubt(&self) -> Option<&'static str> {
        self.project().speed_doubt()
    }

    /// Draw a best-fit curve through the position being shown, or none.
    pub fn set_curve(&mut self, model: Option<Model>) {
        let (Some(axis), object) = (self.way().axis(), self.object) else {
            return;
        };
        // It stays on show with its graph.
        self.chosen = Some((self.kind(), axis.into()));
        self.edit("best fit", |p| {
            let fit = &mut p.objects[object].fit;
            let between = fit.and_then(|f| f.between);
            *fit = model.map(|model| FitChoice {
                axis,
                model,
                between,
            });
        });
    }

    /// Fit only from the point nearest one time to the point nearest another, in the
    /// seconds of the graph.
    pub fn set_stretch(&mut self, between: Option<(f64, f64)>) {
        // The project keeps the time in the video, which the point itself has. Working
        // it out from the graph's could miss the point by a rounding error.
        let at = |time: f64| self.nearest_row(time).map(|row| row.video_time);
        let between = between.and_then(|(a, b)| Some((at(a.min(b))?, at(a.max(b))?)));
        let object = self.object;
        self.adjust("part of the motion", |p| {
            if let Some(fit) = &mut p.objects[object].fit {
                fit.between = between;
            }
        });
    }

    /// Bring one end of the fitted part to the point nearest a time on the graph, but
    /// not past the other end. Moved outwards over a marked bounce, it takes the whole of the
    /// side that it lands on, as no curve goes across one.
    pub fn move_stretch(&mut self, end: End, to: f64) {
        let Some((from, until)) = self.fitted_stretch() else {
            return;
        };
        if let Some(side) = self.side_beyond(end, (from, until), to) {
            return self.set_stretch(Some(side));
        }
        self.set_stretch(Some(match end {
            End::First => (to.min(until), until),
            End::Second => (from, to.max(from)),
        }));
    }

    /// The first and the last time on the other side of a marked bounce, if this end would go
    /// there. Points inside a mark are on neither side, so it goes on to the next.
    fn side_beyond(&self, end: End, (from, until): (f64, f64), to: f64) -> Option<(f64, f64)> {
        let now = self
            .nearest_row(if end == End::First { from } else { until })?
            .part;
        let there = self.nearest_row(to)?;
        let part = match (end, there.is_inside_bounce()) {
            (End::First, true) => there.part - 1,
            (End::Second, true) => there.part + 1,
            _ => there.part,
        };
        let is_beyond = match end {
            End::First => part < now,
            End::Second => part > now,
        };
        let rows = self.worked.analysis.rows.iter();
        let mut side = rows.filter(|row| is_beyond && row.part == part);
        let first = side.next()?.state.time;
        Some((first, side.next_back().map_or(first, |row| row.state.time)))
    }

    /// The same, this many points on or back.
    pub fn step_stretch(&mut self, end: End, points: isize) {
        let Some((from, until)) = self.fitted_stretch() else {
            return;
        };
        let now = match end {
            End::First => from,
            End::Second => until,
        };
        let rows = &self.worked.analysis.rows;
        let Some(place) = rows.iter().position(|row| row.state.time == now) else {
            return;
        };
        let place = place.saturating_add_signed(points).min(rows.len() - 1);
        self.move_stretch(end, rows[place].state.time);
    }

    pub fn kind(&self) -> Kind {
        self.on_show().map_or(Kind::Position, |c| c.0)
    }

    pub fn way(&self) -> Way {
        self.on_show().map_or_else(|| self.clearest_way(), |c| c.1)
    }

    fn on_show(&self) -> Option<(Kind, Way)> {
        self.chosen_in_stack().or(self.chosen)
    }

    /// The way that means something for this kind.
    pub(super) fn way_of(&self, kind: Kind, way: Way) -> Way {
        match (kind, way) {
            (Kind::Position, Way::Overall) => self.clearest_way(),
            _ => way,
        }
    }

    /// One for all objects, as they share the graph.
    fn clearest_way(&self) -> Way {
        let others = self.worked.others.iter().map(|other| &other.analysis);
        let all = others.chain([&self.worked.analysis]);
        Way::clearest(all.map(|analysis| &analysis.rows[..]))
    }

    /// Choose what to draw. Best-fit curves move with it from x to y.
    pub fn draw(&mut self, kind: Kind, way: Way) {
        let way = self.way_of(kind, way);
        if self.has_stack() {
            self.draw_in_stack(kind, way);
            return;
        }
        self.chosen = Some((kind, way));
        let Some(axis) = way.axis() else {
            return;
        };
        let mut fits = self
            .project()
            .objects
            .iter()
            .filter_map(|object| object.fit);
        if fits.all(|fit| fit.axis == axis) {
            return;
        }
        let turn = |p: &mut Project| turn_fits(p, way);
        if self.is_settled() {
            self.edit("best fit", turn);
        } else {
            // Points still arriving belong to the same step as those before.
            self.history.extend(turn);
        }
    }
}
