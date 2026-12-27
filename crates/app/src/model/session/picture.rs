//! The graph on show as a picture, for a report.

use super::{Remark, Session};
use crate::model::{Dot, quantity};
use tracker_core::export::{Part, Picture, Subject};
use tracker_core::notation;

/// Fewer have no scale to draw them to.
const FEWEST: usize = 2;

impl Session {
    /// Whether there are points enough for a graph of what was chosen to draw.
    pub fn has_graph(&self) -> bool {
        let is_enough = |dots: &[Dot]| dots.len() >= FEWEST;
        let mut others = self.other_dots().into_iter();
        is_enough(&self.graph().dots) || others.any(|(_, dots)| is_enough(&dots))
    }

    /// The graph with the objects that are not hidden, and with the curve or without it.
    /// It has the limits of the graph on show, as people save what they see.
    pub fn picture(&self, with_curve: bool) -> Result<Picture, String> {
        if !self.has_graph() {
            return Err(self.too_few_points().into());
        }
        let others = self.other_analyses().filter(|(other, _)| !other.is_hidden);
        // The chosen one lies on top, as on the screen.
        let all = others.chain([(self.chosen_object(), self.analysis())]);
        let subjects = all.map(|(object, analysis)| {
            let name = match self.has_several() {
                true => object.name.as_str(),
                false => "",
            };
            let look = object.look;
            let subject = Subject {
                name,
                look,
                analysis,
            };
            (object.place, subject)
        });
        let subjects: Vec<_> = subjects.collect();
        let quantity = quantity(self.kind(), self.way());
        let limits = self.limits();
        let drawn = Picture::of_motion(&subjects, quantity, notation::now().style.decimal);
        let drawn = drawn.map(|mut picture| {
            picture.limits = [limits.x, limits.y];
            picture
        });
        let drawn = match (self.curve_chosen(), self.fit()) {
            (Some(choice), Some((_, Ok(fit)))) if with_curve => drawn.and_then(|picture| {
                let of = (self.analysis(), choice, quantity);
                picture.with_curve(of, fit, &self.worked.fit_notes)
            }),
            _ => drawn,
        };
        drawn.map_err(|why| why.to_string())
    }

    /// A part of the graph for its picture, from the point of one frame to that of another,
    /// with the numbers that a tool has read from it and what there is to know about them.
    pub fn part_of_picture(
        &self,
        [first, last]: [usize; 2],
        readings: impl IntoIterator<Item = String>,
        remarks: &[Remark],
    ) -> Option<Part> {
        let graph = self.graph();
        Some(Part {
            between: (graph.time_of(first)?, graph.time_of(last)?),
            readings: readings.into_iter().collect(),
            // It leaves out those that it tells anyway.
            warnings: remarks.iter().map(|remark| remark.text.clone()).collect(),
        })
    }
}
