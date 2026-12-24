//! The results on their way out of the program.

use tracker_core::export::{self, Graph, GraphError, Origin};
use tracker_core::table::{Decimal, Table};

/// Pixels across a saved picture: sharp over the whole width of a printed page.
const PICTURE: u32 = 2000;

/// The files that results can be saved as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Csv,
    Xlsx,
    Png,
    Svg,
}

impl Format {
    pub const ALL: [Self; 4] = [Self::Csv, Self::Xlsx, Self::Png, Self::Svg];

    pub fn ending(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Xlsx => "xlsx",
            Self::Png => "png",
            Self::Svg => "svg",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Csv => "Table as CSV",
            Self::Xlsx => "Excel workbook",
            Self::Png => "Graph as PNG",
            Self::Svg => "Graph as SVG",
        }
    }

    /// Whether it holds the graph and nothing else.
    pub fn is_picture(self) -> bool {
        matches!(self, Self::Png | Self::Svg)
    }
}

/// Everything a file is made from, as it was when the user asked for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Export {
    pub format: Format,
    pub table: Table,
    /// Without it a workbook has no page for the graph.
    pub graph: Option<Graph>,
    pub origin: Origin,
}

impl Export {
    /// What goes into the file, or why it cannot be made. This can take a while.
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        let (table, point) = (&self.table, Decimal::Point);
        let graph = || self.graph.as_ref().ok_or(GraphError::NoPoints);
        let picture = match self.format {
            Format::Csv => return Ok(export::csv(table, point).into_bytes()),
            Format::Xlsx => {
                let book = export::xlsx(table, &self.origin, self.graph.as_ref());
                return book.map_err(|why| why.to_string());
            }
            Format::Png => graph().and_then(|graph| export::png(table, graph, point, PICTURE)),
            Format::Svg => graph()
                .and_then(|graph| export::svg(table, graph, point))
                .map(String::into_bytes),
        };
        picture.map_err(|why| why.to_string())
    }
}
