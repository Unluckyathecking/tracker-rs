//! The drawing turned into pixels.

use super::draw::{WIDTH, drawing};
use super::{Graph, GraphError};
use crate::table::{Decimal, Table};
use resvg::tiny_skia::{Color, Pixmap, Transform};
use resvg::usvg::{Font, FontData, FontKey, FontResolver, Options, Resolvers, Tree};
use std::sync::Mutex;

const NARROWEST: u32 = 200;
const WIDEST: u32 = 6000;
/// Times as tall as it is wide. A long title adds lines, and at the widest size
/// each one takes several megabytes of memory.
const TALLEST: f64 = 2.0;

/// The licence of the font below. It has to go wherever the font goes, so a
/// program that saves pictures has to show or include this text.
pub const FONT_LICENCE: &str = include_str!("DejaVu-LICENSE.txt");

/// The graph as a PNG file, `width` pixels wide and as tall as it needs.
/// It is the drawing from [`svg`](super::svg), so the two always agree.
pub fn png(
    table: &Table,
    graph: &Graph,
    decimal: Decimal,
    width: u32,
) -> Result<Vec<u8>, GraphError> {
    if !(NARROWEST..=WIDEST).contains(&width) {
        return Err(GraphError::PictureSize(NARROWEST, WIDEST));
    }
    let drawing = drawing(table, graph, decimal)?;
    if drawing.height > TALLEST * WIDTH {
        return Err(GraphError::TooTall);
    }
    let failed = |e: &dyn std::fmt::Display| GraphError::Picture(e.to_string());
    let font = OneFont::default();
    let resolvers = Resolvers {
        font: &font,
        ..Resolvers::default()
    };
    let tree =
        Tree::from_str(&drawing.svg, &Options::default(), &resolvers).map_err(|e| failed(&e))?;
    if let Some(letter) = font.missing() {
        return Err(GraphError::NoSuchLetter(letter));
    }
    let scale = width as f32 / tree.size().width();
    let height = (tree.size().height() * scale).ceil() as u32;
    let mut pixels = Pixmap::new(width, height).ok_or(GraphError::ImpossibleSize)?;
    // The drawing may end part of the way down the last row.
    pixels.fill(Color::WHITE);
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    pixels.encode_png().map_err(|e| failed(&e))
}

/// Pictures look the same on every computer because the font comes with the
/// program: DejaVu Sans 2.37, from the `dejavu` crate. Its licence allows
/// bundling.
#[derive(Default)]
struct OneFont {
    /// A character that was asked for and is not in the font.
    missing: Mutex<Option<char>>,
}

impl OneFont {
    fn missing(&self) -> Option<char> {
        *self.missing.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl FontResolver for OneFont {
    fn select_font(&self, _: &Font) -> Option<FontKey> {
        Some(FontKey(0))
    }

    fn select_fallback(&self, c: char, _: &Font, _: &[FontKey]) -> Option<FontKey> {
        let mut missing = self.missing.lock().unwrap_or_else(|e| e.into_inner());
        missing.get_or_insert(c);
        None
    }

    fn load(&self, _: FontKey) -> Option<FontData> {
        Some(FontData::new(dejavu::sans::regular(), 0))
    }
}
