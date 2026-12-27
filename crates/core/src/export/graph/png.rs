//! The drawing turned into pixels.

use super::draw::{Drawing, WIDTH, drawing};
use super::{Graph, GraphError, Picture};
use crate::table::{Decimal, Table};
use resvg::tiny_skia::{Color, Pixmap, Transform};
use resvg::usvg::{Font, FontData, FontKey, FontResolver, Options, Resolvers, Tree};
use std::collections::BTreeSet;
use std::fmt::Write;
use std::sync::Mutex;

const NARROWEST: u32 = 200;
const WIDEST: u32 = 6000;
/// Times as tall as it is wide. A long title adds lines, and at the widest size
/// each one takes several megabytes of memory.
const TALLEST: f64 = 2.0;
/// The same with what there is to say about many objects.
const TALLEST_WITH_OBJECTS: f64 = 5.0;

/// Stands for a character that the font lacks. The font has this one.
const BOX: char = '□';
const LACKING: &str = "Note: □ stands for a character that this kind of picture cannot show. \
    An SVG drawing keeps it.";

/// The licence of the font below. It has to go wherever the font goes, so a
/// program that saves pictures has to show or include this text.
pub const FONT_LICENCE: &str = include_str!("DejaVu-LICENSE.txt");

/// How wide a file is: sharp on paper across a whole page, and still small to send.
const WIDTH_OF_FILE: u32 = 2000;

/// A picture as the screen and the clipboard take it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pixels {
    pub width: usize,
    pub height: usize,
    /// Red, green, blue and an opacity that is always whole, row after row from the top.
    pub rgba: Vec<u8>,
}

pub(super) fn file(picture: &Picture) -> Result<Vec<u8>, String> {
    encoded(&shown(picture).map_err(|why| why.to_string())?).map_err(|why| why.to_string())
}

/// The graph as a PNG file, `width` pixels wide and as tall as it needs.
/// It is the drawing from [`svg`](super::svg()), so the two always agree.
pub fn png(
    table: &Table,
    graph: &Graph,
    decimal: Decimal,
    width: u32,
) -> Result<Vec<u8>, GraphError> {
    encoded(&painted(
        &drawing(&Picture::of(table, graph, decimal)?)?,
        width,
    )?)
}

impl Picture {
    /// The same picture as in a PNG file, to be put on the clipboard.
    pub fn pixels(&self) -> Result<Pixels, GraphError> {
        let painted = shown(self)?;
        Ok(Pixels {
            width: painted.width() as usize,
            height: painted.height() as usize,
            rgba: painted.take(),
        })
    }
}

fn encoded(pixels: &Pixmap) -> Result<Vec<u8>, GraphError> {
    let bytes = pixels.encode_png();
    bytes.map_err(|why| GraphError::Picture(why.to_string()))
}

/// With something in the place of each character that the font lacks. Names can be in any
/// language, and a graph with a gap in a name is better than none.
fn shown(picture: &Picture) -> Result<Pixmap, GraphError> {
    let mut lacking = lacking(&drawing(picture)?.svg)?;
    let mut noted = picture.clone();
    for graph in &mut noted.under {
        graph.about.warnings.push(LACKING.into());
    }
    noted.about.warnings.push(LACKING.into());
    loop {
        let mut drawing = match lacking.is_empty() {
            true => drawing(picture)?,
            false => drawing(&noted)?,
        };
        let is_lacking = |c| lacking.contains(&c);
        drawing.svg = drawing.svg.replace(is_lacking, &BOX.to_string());
        if drawing.height > TALLEST_WITH_OBJECTS * WIDTH {
            return Err(GraphError::TooMuchToSay);
        }
        match rendered(&drawing, WIDTH_OF_FILE) {
            // Some are only missed beside others.
            Err(GraphError::NoSuchLetter(letter)) if lacking.insert(letter) => {}
            done => return done,
        }
    }
}

/// Which characters the font lacks. Each is asked for by itself, as only the first in a
/// piece of text is heard of.
fn lacking(svg: &str) -> Result<BTreeSet<char>, GraphError> {
    let asked: BTreeSet<char> = svg.chars().filter(|c| !c.is_ascii()).collect();
    let mut probe =
        String::from("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"9\" height=\"9\">");
    for c in asked {
        let _ = write!(probe, "<text y=\"9\">{c}</text>");
    }
    probe += "</svg>";
    let font = OneFont::default();
    tree(&probe, &font)?;
    Ok(font.missing())
}

fn painted(drawing: &Drawing, width: u32) -> Result<Pixmap, GraphError> {
    if !(NARROWEST..=WIDEST).contains(&width) {
        return Err(GraphError::PictureSize(NARROWEST, WIDEST));
    }
    if drawing.height > TALLEST * WIDTH {
        return Err(GraphError::TooTall);
    }
    rendered(drawing, width)
}

fn tree(svg: &str, font: &OneFont) -> Result<Tree, GraphError> {
    let resolvers = Resolvers {
        font,
        ..Resolvers::default()
    };
    Tree::from_str(svg, &Options::default(), &resolvers)
        .map_err(|why| GraphError::Picture(why.to_string()))
}

fn rendered(drawing: &Drawing, width: u32) -> Result<Pixmap, GraphError> {
    let font = OneFont::default();
    let tree = tree(&drawing.svg, &font)?;
    if let Some(letter) = font.missing().first() {
        return Err(GraphError::NoSuchLetter(*letter));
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
    Ok(pixels)
}

/// Pictures look the same on every computer because the font comes with the
/// program: DejaVu Sans 2.37, from the `dejavu` crate. Its licence allows
/// bundling.
#[derive(Default)]
struct OneFont {
    /// Characters that were asked for and are not in the font.
    missing: Mutex<BTreeSet<char>>,
}

impl OneFont {
    fn missing(&self) -> BTreeSet<char> {
        let missing = self.missing.lock().unwrap_or_else(|e| e.into_inner());
        missing.clone()
    }
}

impl FontResolver for OneFont {
    fn select_font(&self, _: &Font) -> Option<FontKey> {
        Some(FontKey(0))
    }

    fn select_fallback(&self, c: char, _: &Font, _: &[FontKey]) -> Option<FontKey> {
        let mut missing = self.missing.lock().unwrap_or_else(|e| e.into_inner());
        missing.insert(c);
        None
    }

    fn load(&self, _: FontKey) -> Option<FontData> {
        Some(FontData::new(dejavu::sans::regular(), 0))
    }
}
