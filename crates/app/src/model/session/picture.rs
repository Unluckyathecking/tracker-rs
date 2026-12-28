//! The graph on show as a picture, for a report.

use super::{Remark, Session};
use crate::model::{Dot, Kind, Way, quantity};
use tracker_core::export::{Part, Picture, Subject};
use tracker_core::notation;

/// Fewer have no scale to draw them to.
const FEWEST: usize = 2;

impl Session {
    /// Whether there are points enough for a graph of what was chosen to draw.
    pub fn has_graph(&self) -> bool {
        self.has_points_for((self.kind(), self.way()))
    }

    /// Whether there are points enough for any of the graphs under one another.
    pub fn has_any_graph(&self) -> bool {
        self.graphs().into_iter().any(|g| self.has_points_for(g))
    }

    fn has_points_for(&self, (kind, way): (Kind, Way)) -> bool {
        let is_enough = |dots: &[Dot]| dots.len() >= FEWEST;
        let mut others = self.other_dots_of(kind, way).into_iter();
        is_enough(&self.graph_of(kind, way).dots) || others.any(|(_, dots)| is_enough(&dots))
    }

    /// The graph with the objects that are not hidden, and with the curve or without it.
    /// It has the limits of the graph on show, as people save what they see.
    pub fn picture(&self, with_curve: bool) -> Result<Picture, String> {
        self.picture_of((self.kind(), self.way()), with_curve)
    }

    /// The graphs beside the chosen one, by their places from the top, without curves as on
    /// the screen. One without points enough is left out.
    pub fn other_pictures(&self) -> Result<Vec<(usize, Picture)>, String> {
        let graphs = self.graphs().into_iter().enumerate();
        let others = graphs.filter(|(place, _)| *place != self.chosen_graph());
        let drawn = others.filter(|(_, graph)| self.has_points_for(*graph));
        drawn
            .map(|(place, graph)| Ok((place, self.picture_of(graph, false)?)))
            .collect()
    }

    fn picture_of(&self, (kind, way): (Kind, Way), with_curve: bool) -> Result<Picture, String> {
        if !self.has_points_for((kind, way)) {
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
        let quantity = quantity(kind, way);
        let limits = self.limits_of(quantity.symbol());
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
