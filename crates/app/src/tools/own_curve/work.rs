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
    /// The first and the last time that the curve is for.
    span: (f64, f64),
}

/// What came of it.
#[derive(Clone, Debug)]
pub struct Found {
    pub fit: PointsFit,
    /// Along the curve, over the points that it was fitted to. The line is broken where the
    /// equation has no value.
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
        let points = analysis.points(quantity, between);
        // With a number that is none, a question would never be the same as itself.
        points.check().map_err(|why| words::why(&why))?;
        Ok(Self {
            equation: typed.equation.clone(),
            held: said(true),
            starts: said(false),
            quantity,
            length: analysis.unit.clone(),
            between,
            // A curve stays on one side of a marked bounce.
            span: points.span().unwrap_or((first.state.time, last.state.time)),
            points,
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
        Ok(Found {
            fit,
            line: line.collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::model;
    use super::*;
    use crate::model::testing::followed;
    use crate::model::{Kind, Way};
    use tracker_core::fit::Doubt;
    use tracker_core::geom::Point;
    use tracker_core::project::Bounce;

    /// An object thrown upwards.
    fn thrown() -> Session {
        let mut session = followed(0..0);
        session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
        session.length_text = "2".into();
        session.set_length();
        session
    }

    fn found(session: &mut Session, equation: &str, part: Option<Part>) -> (Question, Found) {
        model::write(session, equation, part).unwrap();
        let typed = model::typed(session).unwrap();
        let curve = model::parse(equation).unwrap();
        let question = Question::of(session, &typed, &curve, part).unwrap();
        let found = question.answer(&|| true).unwrap();
        (question, found)
    }

    #[test]
    fn the_line_is_broken_where_the_equation_has_no_value() {
        let mut session = thrown();
        session.draw(Kind::Position, Way::Up);
        let rows = &session.analysis().rows;
        let [a, b] = [30, 31].map(|k| rows[k].state.time);
        let (middle, half) = ((a + b) / 2.0, (b - a) / 4.0);
        // It has one at every point, but not between these two.
        let equation = format!("h + u*t - g*t^2/2 + 0*ln(abs(t - {middle}) - {half})");
        let (_, found) = found(&mut session, &equation, None);
        let has_value = |[t, value]: &[f64; 2]| ((t - middle).abs() > half) == value.is_finite();
        assert_eq!(found.line.len(), PLACES);
        assert!(found.line.iter().all(has_value));
        let gap = found.line.iter().filter(|p| !p[1].is_finite());
        assert!(gap.count() > 0);
    }

    /// The core doubts that the ± is large enough, which is not what is wrong with it.
    #[test]
    fn speeds_get_one_piece_of_advice_on_their_uncertainties() {
        let mut session = thrown();
        session.draw(Kind::Velocity, Way::Up);
        let part = Some(Part::between(5, 25));
        let (question, speeds) = found(&mut session, "u - g*t", part);
        let is_small = |doubt: &Doubt| matches!(doubt, Doubt::Linked | Doubt::TooShort);
        assert!(
            speeds.fit.doubts.iter().any(is_small),
            "{:?}",
            speeds.fit.doubts
        );
        let remarks = words::remarks(&session, &question, &speeds);
        assert_eq!(remarks[0].text, words::ROUGH);
        let is_other = |text: &str| text.contains("uncertainty may be too small");
        assert!(!remarks.iter().any(|remark| is_other(&remark.text)));

        // Without a ±, there is nothing to say of it.
        let (question, wrong) = found(&mut session, "u + 0*t", None);
        assert!(wrong.fit.doubts.contains(&Doubt::Misses));
        let remarks = words::remarks(&session, &question, &wrong);
        assert!(remarks[0].text.starts_with("The curve misses the points"));
        assert!(!remarks.iter().any(|remark| remark.text == words::ROUGH));
    }

    /// As a ready-made curve does. The ball is thrown again between two frames.
    #[test]
    fn a_curve_uses_one_side_of_a_marked_bounce() {
        for (kind, equation) in [
            (Kind::Position, "h + u*t - g*t^2/2"),
            (Kind::Velocity, "u - g*t"),
        ] {
            let mut session = thrown();
            session.draw(kind, Way::Up);
            session.mark_bounce(Bounce::after(20), None).unwrap();
            let (question, one) = found(&mut session, equation, None);
            let rows = &session.analysis().rows;
            let [first, last] = [21, 59].map(|k| rows[k].state.time);
            assert_eq!(question.span, (first, last), "{kind:?}");
            assert_eq!(one.fit.count, 39);
            let line = [one.line[0][0], one.line[PLACES - 1][0]];
            assert!((line[0] - first).abs() < 1e-9 && (line[1] - last).abs() < 1e-9);
            let is_told = |remark: &crate::model::Remark| remark.text.contains("frames 21 to 59");
            assert!(
                words::remarks(&session, &question, &one)
                    .iter()
                    .any(is_told)
            );
            // The other side, if its ends are chosen.
            let part = Some(Part::between(2, 18));
            let (question, _) = found(&mut session, equation, part);
            assert!(question.span.1 < first);
        }
    }
}
