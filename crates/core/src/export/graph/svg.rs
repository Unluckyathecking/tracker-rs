//! The drawing as an SVG file, which stays sharp at any size.

use super::draw::drawing;
use super::{Graph, GraphError, Picture};
use crate::table::{Decimal, Table};

/// The graph as a drawing that stays sharp at any size.
pub fn svg(table: &Table, graph: &Graph, decimal: Decimal) -> Result<String, GraphError> {
    let drawing = drawing(&Picture::of(table, graph, decimal)?)?;
    Ok(drawing.svg)
}

pub(super) fn file(picture: &Picture) -> Result<Vec<u8>, String> {
    let drawing = drawing(picture).map_err(|why| why.to_string())?;
    Ok(drawing.svg.into_bytes())
}
