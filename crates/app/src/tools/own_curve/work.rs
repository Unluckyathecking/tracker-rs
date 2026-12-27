//! Fitting a typed curve away from the window.

use super::model::{Part, Typed, shown};
use super::words;
use crate::model::{Session, Work};
use std::sync::Arc;
use tracker_core::analysis::Quantity;
use tracker_core::custom::{Curve, Points, PointsFit, fit_points};

/// Places along the drawn curve.
const PLACES: usize = 500;

/// All that the answer depends on. The rest of the project may change meanwhile.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub equation: String,
    /// One for each number in the equation.
    pub held: Vec<Option<f64>>,
    pub starts: Vec<Option<f64>>,
    pub quantity: Quantity,
    /// The unit of length.
    pub length: String,
    points: Points,
    /// By the times of the video.
    pub between: Option<(f64, f64)>,
    /// The first and the last time on the graph.
    span: (f64, f64),
}

/// What came of it.
#[derive(Clone, Debug)]
pub struct Found {
    pub fit: PointsFit,
    /// Along the curve, over the points that it was fitted to.
    pub line: Vec<[f64; 2]>,
}

/// The answer to a question, or why there is none.
#[derive(Clone, Debug)]
pub struct Answered {
    pub question: Arc<Question>,
    pub found: Result<Found, String>,
}

impl Question {
    /// With this part of the graph, or all of it.
    pub fn of(
        session: &Session,
        typed: &Typed,
        curve: &Curve,
        part: Option<Part>,
    ) -> Result<Self, String> {
        let quantity = shown(session);
        let analysis = session.analysis();
        let rows = analysis.rows.iter();
        let rows = rows.filter(|row| quantity.of(&row.state).is_some());
        let is_in = |frame| part.is_none_or(|part| (part.first..=part.last).contains(&frame));
        let mut rows = rows.filter(|row| is_in(row.frame));
        let first = rows.next().ok_or(words::NO_POINTS)?;
        let last = rows.next_back().unwrap_or(first);
        let between = part.map(|_| (first.video_time, last.video_time));
        let said = |is_held: bool| {
            let names = curve.parameters.iter();
            let said = names.map(|name| typed.constant(name).filter(|c| c.is_held == is_held));
            said.map(|constant| constant.map(|c| c.value)).collect()
        };
        Ok(Self {
            equation: typed.equation.clone(),
            held: said(true),
            starts: said(false),
            points: analysis.points(quantity, between),
            quantity,
            length: analysis.unit.clone(),
            between,
            span: (first.state.time, last.state.time),
        })
    }

    pub fn work(self: &Arc<Self>, key: &'static str) -> Work {
        let question = self.clone();
        Work::new(key, move |_, is_wanted| {
            Ok(Answered {
                question: question.clone(),
                found: question.answer(is_wanted),
            })
        })
    }

    pub fn answer(&self, is_wanted: &dyn Fn() -> bool) -> Result<Found, String> {
        let curve = Curve::parse(&self.equation, "t").map_err(|why| why.to_string())?;
        let fit = fit_points(&curve, &self.points, &self.held, &self.starts, is_wanted);
        let fit = fit.map_err(|why| words::why(&why))?;
        let values = fit.values();
        let (from, to) = self.span;
        let line = (0..PLACES).map(|k| {
            let t = from + (to - from) * k as f64 / (PLACES - 1) as f64;
            [t, curve.at(&values, t)]
        });
        let line = line.filter(|[_, value]| value.is_finite()).collect();
        Ok(Found { fit, line })
    }
}
