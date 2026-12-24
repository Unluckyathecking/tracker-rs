//! The results as they leave the program.

use super::Session;
use crate::model::graph::{Kind, quantity};
use crate::model::{Export, Format};
use tracker_core::analysis::Analysis;
use tracker_core::calibration::Scale;
use tracker_core::export::{BestFit, Graph, GraphError, Origin, clipboard};
use tracker_core::project::Project;
use tracker_core::table::{Decimal, Table};

impl Session {
    /// Whether there are results to take out. Not while points are still arriving, as
    /// a file with half of them looks like any other.
    pub fn can_export(&self) -> bool {
        self.is_settled() && !self.analysis().rows.is_empty()
    }

    /// Whether they make a graph. One point has no scale to draw it to.
    pub fn has_graph(&self) -> bool {
        self.graph().dots.len() > 1
    }

    /// Every number of the object, and how far each point is from the curve if one is on
    /// show. [`Self::table`] adds what the tools have.
    pub(super) fn own_table(&self) -> Table {
        match (self.curve_chosen(), self.fit()) {
            (Some(choice), Some((_, Ok(fit)))) => self.analysis().table_with_fit(choice, fit),
            _ => self.analysis().table(),
        }
    }

    /// The table as text to paste into a spreadsheet.
    pub fn text_to_paste(&self) -> String {
        clipboard(&self.table(), Decimal::Point)
    }

    /// What a file is made from, or why there can be none.
    pub fn export(&self, format: Format) -> Result<Export, String> {
        let table = self.table();
        let graph = if format != Format::Csv && self.has_graph() {
            Some(self.drawing(&table).map_err(|why| why.to_string())?)
        } else {
            None
        };
        Ok(Export {
            format,
            table,
            graph,
            origin: self.origin(),
        })
    }

    /// The graph on show.
    fn drawing(&self, table: &Table) -> Result<Graph, GraphError> {
        let x = Analysis::TIME_COLUMN;
        let y = quantity(self.kind(), self.way()).column();
        let best_fit = match (self.curve_chosen(), self.fit()) {
            (Some(choice), Some((_, Ok(fit)))) if self.kind() == Kind::Position => {
                let between = self.analysis().fitted_between(choice);
                Some(BestFit::new(fit, table, x, y, between, Decimal::Point)?)
            }
            // Its equation and values are about the position, and this is its slope.
            (_, Some((_, Ok(fit)))) => Some(BestFit {
                equation: "from the curve fitted to the positions".into(),
                values: Vec::new(),
                curve: self.curve().into_iter().map(|[t, v]| (t, v)).collect(),
                doubts: fit.doubts.clone(),
            }),
            _ => None,
        };
        Ok(Graph {
            title: String::new(),
            x,
            y,
            best_fit,
        })
    }

    fn origin(&self) -> Origin {
        let project = self.project();
        Origin {
            video: self.clip.name.clone(),
            scale: scale(project),
            frame_rate: frame_rate(project),
            smoothing: format!(
                "Each speed and acceleration is from a curve through {} points",
                project.window
            ),
            notes: self.notes(),
        }
    }

    /// What to be wary of. The file has to say all of it, as the window is not there to.
    fn notes(&self) -> Vec<String> {
        let (no_curve, of_curve) = match self.fit() {
            Some((_, Ok(_))) => (None, self.worked.fit_notes.as_slice()),
            Some((_, Err(why))) => (Some(why.clone()), &[][..]),
            None => (None, &[][..]),
        };
        let others = (self.project().objects.len() > 1).then(|| {
            let name = &self.object().name;
            format!("The project has more objects. Only \"{name}\" is in this file.")
        });
        no_curve
            .into_iter()
            .chain(of_curve.iter().cloned())
            .chain(self.analysis().notes.iter().cloned())
            .chain(others)
            .collect()
    }
}

/// What was measured in the video, and how long the user said it is.
fn scale(project: &Project) -> String {
    let unit = &project.calibration.unit;
    match project.calibration.scale {
        Some(Scale::Line { a, b, length }) => {
            let pixels = a.distance(b);
            format!("A line {pixels:.1} pixels long was set as {length} {unit}")
        }
        Some(Scale::Rectangle { width, height, .. }) => {
            format!("A rectangle in the video was set as {width} {unit} by {height} {unit}")
        }
        None => "None, so lengths are in pixels".into(),
    }
}

/// Empty if the file does not tell.
fn frame_rate(project: &Project) -> String {
    let rate = (100.0 * project.clip.rate).round() / 100.0;
    match project.filmed_at {
        _ if project.clip.rate <= 0.0 => String::new(),
        Some(filmed) => {
            format!("Filmed at {filmed} frames a second, played back at {rate}")
        }
        None => format!("{rate} frames a second"),
    }
}
