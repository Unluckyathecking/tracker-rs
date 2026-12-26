//! What a part of the graph says: its gradient, the area under it and its average.

use super::graph::{Graph, Kind, quantity};
use super::words::{tidy_unit, told};
use super::{End, Remark, Session};
use tracker_core::analysis::{Row, unit};
use tracker_core::fit::{Doubt, FitError, Model};
use tracker_core::geom::Measured;
use tracker_core::project::{Axis, FitChoice};
use tracker_core::stats::{Note, area, change};

const FEWEST: usize = 3;

/// From one point of the graph to another, by their frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub first: usize,
    pub last: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PartReading {
    /// Such as `Part from 0.10 s to 0.45 s, 22 points`.
    pub stretch: String,
    /// Such as `Area = 1.20 ± 0.01 m`, or why there is none.
    pub numbers: Vec<String>,
    /// What each of them means here.
    pub about: Vec<String>,
    /// What to know before trusting them, the most serious first.
    pub remarks: Vec<Remark>,
}

impl Part {
    /// Between two frames, in either order.
    pub fn between(a: usize, b: usize) -> Self {
        Self {
            first: a.min(b),
            last: a.max(b),
        }
    }

    /// The whole graph.
    pub fn whole(graph: &Graph) -> Option<Self> {
        let (first, last) = (graph.dots.first()?, graph.dots.last()?);
        Some(Self::between(first.frame, last.frame))
    }

    /// As much of it as the graph has points for. A velocity needs more of them than a
    /// position, so graphs do not all start and end in the same frame.
    pub fn on(self, graph: &Graph) -> Option<Self> {
        let is_in = |frame: usize| (self.first..=self.last).contains(&frame);
        let mut frames = graph.dots.iter().map(|dot| dot.frame);
        let first = frames.clone().find(|frame| is_in(*frame))?;
        let last = frames.rfind(|frame| is_in(*frame))?;
        Some(Self { first, last })
    }

    /// With one end in another frame, but never past the other end.
    pub fn moved(self, end: End, frame: usize) -> Self {
        match end {
            End::First => Self {
                first: frame.min(self.last),
                ..self
            },
            End::Second => Self {
                last: frame.max(self.first),
                ..self
            },
        }
    }
}

impl Graph {
    /// The frame of the point nearest to a time.
    pub fn nearest(&self, time: f64) -> Option<usize> {
        let away = |t: f64| (t - time).abs();
        let nearest = |a: &&super::Dot, b: &&super::Dot| away(a.time).total_cmp(&away(b.time));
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
    /// Read a part of the graph on show, or say why it cannot be read. The curve that is
    /// chosen has no say in it.
    pub fn read(&self, part: Part) -> Result<PartReading, String> {
        let Some(axis) = self.way().axis() else {
            return Err("Choose Across (x) or Up (y) above the graph to read it.".into());
        };
        let quantity = quantity(self.kind(), self.way());
        let is_in = |row: &&Row| {
            (part.first..=part.last).contains(&row.frame) && quantity.of(&row.state).is_some()
        };
        let rows: Vec<&Row> = self.analysis().rows.iter().filter(is_in).collect();
        let [first, _, .., last] = rows[..] else {
            return Err(too_few(FEWEST));
        };
        let gradient = self.gradient_of(axis, first, last);
        let total = self.total(first, last);
        let (start, end) = (self.clock(first.frame), self.clock(last.frame));
        Ok(PartReading {
            stretch: format!("Part from {start} to {end}, {} points", rows.len()),
            numbers: [gradient.numbers, total.numbers].concat(),
            about: [gradient.about, total.about].concat(),
            remarks: self.remarks_on(axis, first, last, gradient.remarks),
        })
    }

    /// Of a straight line through the part. Neighbouring speeds are worked out from the same
    /// points, so for a velocity it comes from the places: as steady an acceleration as
    /// makes a velocity graph straight makes a parabola of them.
    fn gradient_of(&self, axis: Axis, first: &Row, last: &Row) -> Said {
        let (model, which, seconds, about) = match self.kind() {
            Kind::Position => (
                Model::Line,
                1,
                -1,
                "The gradient is the velocity. It is that of the best straight line through the part.",
            ),
            Kind::Velocity => (
                Model::Parabola,
                2,
                -2,
                "The gradient is the acceleration, if that was steady in this part.",
            ),
            Kind::Acceleration => return Said::default(),
        };
        let choice = FitChoice {
            axis,
            model,
            between: Some((first.video_time, last.video_time)),
        };
        let none = |why: &str| Said {
            numbers: vec![format!("No gradient: {why}")],
            ..Said::default()
        };
        let (fit, notes) = match self.analysis().fit_with_notes(choice) {
            Ok(found) => found,
            Err(FitError::TooFewPoints(least)) => return none(&too_few(least)),
            Err(_) => return none("These points are not enough for one."),
        };
        let notes = notes.iter().map(|note| Remark::warning(of_part(note)));
        if fit.doubts.contains(&Doubt::Misses) {
            return Said {
                remarks: notes.collect(),
                ..none("This part is not straight. Choose a shorter one.")
            };
        }
        let doubts = fit.doubts.iter().filter_map(|doubt| about_line(*doubt));
        let gap = self.gap(first, last);
        let unit = unit(&self.analysis().unit, 1, seconds);
        Said {
            numbers: vec![number("Gradient", fit.parameters[which], &unit)],
            about: vec![about.into()],
            remarks: notes.chain(gap).chain(doubts).collect(),
        }
    }

    /// A curve can be drawn over a gap, but nobody saw what happened there.
    fn gap(&self, first: &Row, last: &Row) -> Option<Remark> {
        let (times, readings) = self.analysis().readings(quantity(self.kind(), self.way()));
        let (from, to) = (first.state.time, last.state.time);
        match area(&times, &readings, from, to).ok()?.note? {
            Note::Gap { from, to } => Some(Remark::warning(format!(
                "There are no points between {from:.2} s and {to:.2} s. The gradient is only \
                 right if nothing else happened there."
            ))),
            _ => None,
        }
    }

    /// The area under the part and its average. Adding up every speed would add up all their
    /// errors too. The two ends say the same, with a much smaller ±, and need no guess at
    /// what happened in a gap.
    fn total(&self, first: &Row, last: &Row) -> Said {
        let (of, seconds, about) = match self.kind() {
            Kind::Position => {
                return Said {
                    about: vec!["For an area or an average, draw the velocity.".into()],
                    ..Said::default()
                };
            }
            Kind::Velocity => (
                Kind::Position,
                0,
                "The area is the displacement, from the positions at both ends. Area below the \
                 axis counts as negative.",
            ),
            Kind::Acceleration => (
                Kind::Velocity,
                -1,
                "The area is the change in velocity, from the velocities at both ends. Area \
                 below the axis counts as negative.",
            ),
        };
        let (times, ends) = self.analysis().readings(quantity(of, self.way()));
        let at = |row: &Row| Some(&ends[times.iter().position(|t| *t == row.state.time)?]);
        let (Some(start), Some(end)) = (at(first), at(last)) else {
            return Said::default();
        };
        let area = change(start, end).measured();
        let time = last.state.time - first.state.time;
        let average = Measured::new(area.value / time, area.sigma / time);
        let unit = |seconds| unit(&self.analysis().unit, 1, seconds);
        Said {
            numbers: vec![
                number("Area", area, &unit(seconds)),
                number("Average", average, &unit(seconds - 1)),
            ],
            about: vec![
                about.into(),
                "The average is the area divided by the time.".into(),
            ],
            ..Said::default()
        }
    }

    fn remarks_on(
        &self,
        axis: Axis,
        first: &Row,
        last: &Row,
        of_gradient: Vec<Remark>,
    ) -> Vec<Remark> {
        let analysis = self.analysis();
        let doubts = analysis.doubts.iter().filter(|doubt| doubt.is_warning());
        let doubts = doubts.map(|doubt| Remark::warning(doubt.to_string()));
        let unchecked = analysis.unchecked(FitChoice {
            axis,
            model: Model::Line,
            between: Some(self.reach(first, last)),
        });
        let is_advice = self.is_check_advice();
        let unchecked = unchecked.map(|text| match is_advice {
            true => Remark {
                text: format!("Note: {}", of_part(&text)),
                is_warning: false,
                is_advice,
            },
            false => Remark::warning(of_part(&text)),
        });
        let distance = &analysis.distance_doubt;
        let zero = self.measured_from();
        let notes = analysis.notes.iter();
        let notes = notes.filter(|note| zero != Some(note.as_str()));
        // Every number is wrong then, and not only the gradient.
        let notes = notes.filter(|note| distance.as_ref() != Some(*note));
        let notes = notes.cloned().map(Remark::warning);
        let (warnings, others): (Vec<_>, Vec<_>) =
            of_gradient.into_iter().partition(|r| r.is_warning);
        doubts
            .chain(unchecked)
            .chain(distance.clone().map(Remark::warning))
            .chain(warnings)
            .chain(notes)
            .chain(others)
            .collect()
    }

    /// The times of all points that the numbers come from. The velocity at an end comes from
    /// a few points on both sides of it.
    fn reach(&self, first: &Row, last: &Row) -> (f64, f64) {
        let rows = &self.analysis().rows;
        let beside = match self.kind() {
            Kind::Acceleration => self.project().window / 2,
            _ => 0,
        };
        let place = |of: &Row| rows.partition_point(|row| row.frame < of.frame);
        let start = place(first).saturating_sub(beside);
        let end = (place(last) + beside).min(rows.len() - 1);
        (rows[start].video_time, rows[end].video_time)
    }
}

/// What there is to say of one number or two.
#[derive(Default)]
struct Said {
    numbers: Vec<String>,
    about: Vec<String>,
    remarks: Vec<Remark>,
}

fn number(name: &str, value: Measured, unit: &str) -> String {
    format!("{name} = {}", told(value, &tidy_unit(unit)))
}

/// What the core says of a curve, for a part that the user put none through.
fn of_part(told: &str) -> String {
    told.replace("The curve uses", "This part uses")
        .replace("off the curve", "off the rest of this part")
        .replace("Try another curve", "Choose a shorter part")
}

/// The same for what makes its ± doubtful.
fn about_line(doubt: Doubt) -> Option<Remark> {
    let why = match doubt {
        Doubt::Linked => "neighbouring points lie off a straight line together",
        Doubt::TooShort => "there are too few points to tell",
        // Neither a line nor a parabola can be half a swing.
        Doubt::HardlyMoved | Doubt::Misses | Doubt::TwiceEachSwing => return None,
    };
    Some(Remark {
        text: format!(
            "The ± of the gradient may be too small, because {why}. If the part looks bent, choose \
             a shorter one."
        ),
        is_warning: false,
        is_advice: false,
    })
}

fn too_few(least: usize) -> String {
    format!("Choose a part with at least {least} points.")
}

#[cfg(test)]
mod tests;
