//! What the points in a part of the graph say when they are taken together.

use super::pattern::{Pattern, drift, pattern};
use crate::model::{End, Graph, Kind, Remark, Session, quantity, tidy_unit, told};
use tracker_core::analysis::Row;
use tracker_core::fit::Model;
use tracker_core::geom::Measured;
use tracker_core::project::{Axis, FitChoice};
use tracker_core::stats::{Reading, Summary, summarise};

const FEWEST: usize = 2;

/// With this many points a spread is typically still out by a quarter.
const ENOUGH: usize = 10;

/// From one point of the graph to another, by their frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    pub first: usize,
    pub last: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Summed {
    /// Such as `22 points, from 0.10 s to 0.45 s`.
    pub stretch: String,
    /// Such as `Mean = 1.20 ± 0.01 m`, or why there is none.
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

/// Take the points in a part of the graph on show together, or say why that cannot be done.
/// The curve that is chosen has no say in it.
pub fn sum_up(session: &Session, part: Part) -> Result<Summed, String> {
    let analysis = session.analysis();
    let quantity = quantity(session.kind(), session.way());
    let is_in = |row: &&Row| {
        (part.first..=part.last).contains(&row.frame) && quantity.of(&row.state).is_some()
    };
    let rows: Vec<&Row> = analysis.rows.iter().filter(is_in).collect();
    let few = || format!("Choose a part with at least {FEWEST} points.");
    let [first, .., last] = rows[..] else {
        return Err(few());
    };
    let (from, to) = (first.state.time, last.state.time);
    let (times, readings) = analysis.readings(quantity);
    let readings = times.iter().zip(readings);
    let readings = readings.filter(|(time, _)| (from..=to).contains(*time));
    let readings: Vec<Reading> = readings.map(|(_, reading)| reading).collect();
    let summary = summarise(&readings).map_err(|why| why.to_string())?;
    if summary.count < FEWEST {
        return Err(few());
    }
    let drift = line(session, first, last).and_then(|line| drift(analysis, line, to - from));
    let pattern = pattern(&readings, &summary, drift);
    let unit = tidy_unit(&quantity.unit(&analysis.unit));
    let (start, end) = (session.clock(first.frame), session.clock(last.frame));
    Ok(Summed {
        stretch: format!("{} points, from {start} to {end}", summary.count),
        numbers: numbers(&summary, pattern, &unit),
        about: about(&summary, pattern),
        remarks: remarks(session, first, last, &summary, pattern),
    })
}

/// What shows a steady change of the values. Neighbouring velocities are worked out from the
/// same points, so for them it goes through the places. There is none for the others.
fn line(session: &Session, first: &Row, last: &Row) -> Option<FitChoice> {
    let model = match session.kind() {
        Kind::Position => Model::Line,
        Kind::Velocity => Model::Parabola,
        Kind::Acceleration => return None,
    };
    Some(FitChoice {
        axis: session.way().axis()?,
        model,
        between: Some((first.video_time, last.video_time)),
    })
}

fn numbers(summary: &Summary, pattern: Pattern, unit: &str) -> Vec<String> {
    let number = |name: &str, value: Measured| format!("{name} = {}", told(value, unit));
    let mut numbers = vec![number("Mean", summary.mean.measured())];
    let spread = summary.deviation.as_ref().map(Reading::measured);
    match (pattern, spread) {
        (Pattern::Changes, _) => numbers
            .push("No spread or standard error: the values change with time in this part.".into()),
        (_, Some(spread)) => numbers.push(number("Spread", spread)),
        (_, None) => {}
    }
    match (pattern, summary.standard_error) {
        (Pattern::Changes, _) => {}
        (Pattern::Separate, Some(error)) => {
            numbers.push(number(
                "Standard error",
                Measured::new(two_figures(error), 0.0),
            ));
        }
        _ => numbers.push(
            "No standard error: neighbouring points are off together, so it would be too small."
                .into(),
        ),
    }
    numbers.push(number("Smallest", summary.minimum.measured()));
    numbers.push(number("Largest", summary.maximum.measured()));
    numbers
}

/// More would claim too much for a number that has no uncertainty beside it.
fn two_figures(value: f64) -> f64 {
    format!("{value:.1e}").parse().unwrap_or(value)
}

fn about(summary: &Summary, pattern: Pattern) -> Vec<String> {
    const MEAN: &str = "The mean counts every point once.";
    const SPREAD: &str = "The spread is the sample standard deviation: about how far a point \
                          lies from the mean.";
    let told: &[&str] = match pattern {
        Pattern::Changes => &[
            "The points do not scatter about one steady value. Most of their differences are the \
             change itself, so to call them a spread would be wrong. Choose a part where the \
             graph is level.",
            "The mean counts every point once. It depends on which part you choose, and its ± \
             only counts errors in measuring.",
        ],
        Pattern::Linked => &[
            MEAN,
            SPREAD,
            "The standard error is for separate readings, and neighbouring points here share \
             their errors. Use the ± of the mean. It allows for that.",
        ],
        Pattern::SeenLinked => &[MEAN, SPREAD],
        Pattern::Separate => &[
            MEAN,
            SPREAD,
            "The standard error is the spread divided by the square root of the number of \
             points. It is one standard error and not a 95 % range. It leaves out errors that \
             move all points together, such as that of the scale.",
        ],
    };
    let mut about: Vec<String> = told.iter().map(|text| (*text).into()).collect();
    let is_hidden = |spread: Measured| spread.value < 1.96 * spread.sigma;
    let spread = summary.deviation.as_ref().map(Reading::measured);
    if pattern != Pattern::Changes && spread.is_some_and(is_hidden) {
        about.push("Errors in measuring could explain all of this spread.".into());
    }
    about
}

fn remarks(
    session: &Session,
    first: &Row,
    last: &Row,
    summary: &Summary,
    pattern: Pattern,
) -> Vec<Remark> {
    let analysis = session.analysis();
    let doubts = analysis.doubts.iter().filter(|doubt| doubt.is_warning());
    let doubts = doubts.map(|doubt| Remark::warning(doubt.to_string()));
    let unchecked = analysis.unchecked(FitChoice {
        // Places are to check whichever way they are read.
        axis: session.way().axis().unwrap_or(Axis::X),
        model: Model::Line,
        between: Some(reach(session, first, last)),
    });
    let is_advice = session.is_check_advice();
    let unchecked = unchecked.map(|text| {
        let text = text.replace("The curve uses", "This part uses");
        match is_advice {
            true => Remark {
                text: format!("Note: {text}"),
                is_warning: false,
                is_advice,
            },
            false => Remark::warning(text),
        }
    });
    let seen = (pattern == Pattern::SeenLinked).then(|| {
        Remark::warning(
            "The ± of the mean may be too small too, because neighbouring points follow one \
             another more closely than chance allows."
                .into(),
        )
    });
    let zero = session.measured_from();
    let distance = &analysis.distance_doubt;
    let notes = analysis.notes.iter();
    let notes = notes.filter(|note| zero != Some(note.as_str()));
    // Every number is wrong then, so it comes first.
    let notes = notes.filter(|note| distance.as_ref() != Some(*note));
    let count = summary.count;
    let few = (count < ENOUGH && pattern != Pattern::Changes).then(|| Remark {
        text: format!("With only {count} points, the spread is rough."),
        is_warning: false,
        is_advice: false,
    });
    doubts
        .chain(unchecked)
        .chain(distance.clone().map(Remark::warning))
        .chain(seen)
        .chain(notes.cloned().map(Remark::warning))
        .chain(few)
        .collect()
}

/// The times of all points that the numbers come from. A velocity or an acceleration comes
/// from a few points on both sides of it.
fn reach(session: &Session, first: &Row, last: &Row) -> (f64, f64) {
    let rows = &session.analysis().rows;
    let beside = match session.kind() {
        Kind::Position => 0,
        _ => session.project().window / 2,
    };
    let place = |of: &Row| rows.partition_point(|row| row.frame < of.frame);
    let start = place(first).saturating_sub(beside);
    let end = place(last).saturating_add(beside).min(rows.len() - 1);
    (rows[start].video_time, rows[end].video_time)
}

#[cfg(test)]
mod tests;
