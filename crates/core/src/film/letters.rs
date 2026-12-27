//! Words drawn once and then put on many pictures.

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Font, FontData, FontKey, FontResolver, Options, Resolvers, Tree};
use std::sync::atomic::{AtomicBool, Ordering};

/// One line of light letters with dark edges, which show on any picture.
pub struct Line {
    pub pixels: Pixmap,
    /// Rows of it above the line that the letters stand on.
    pub above: i32,
    /// Whether some of its letters are not in the font, so that boxes stand for them.
    pub has_boxes: bool,
}

impl Line {
    /// In white. Nothing if there is nothing to see.
    pub fn new(text: &str, size: f32) -> Option<Self> {
        Self::coloured(text, size, [255; 3])
    }

    pub fn coloured(text: &str, size: f32, [red, green, blue]: [u8; 3]) -> Option<Self> {
        const EDGE: f32 = 1.0;
        let thick = 0.22 * size;
        let text = safe(text);
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><text xml:space="preserve" font-size="{size}" fill="rgb({red},{green},{blue})" stroke="#000" stroke-opacity="0.7" stroke-width="{thick}" stroke-linejoin="round" paint-order="stroke">{text}</text></svg>"##
        );
        let font = OneFont::default();
        let resolvers = Resolvers {
            font: &font,
            ..Resolvers::default()
        };
        let tree = Tree::from_str(&svg, &Options::default(), &resolvers).ok()?;
        let covers = tree.root().abs_stroke_bounding_box()?;
        let left = (covers.left() - EDGE).floor();
        let top = (covers.top() - EDGE).floor();
        let width = (covers.right() + EDGE - left).ceil() as u32;
        let height = (covers.bottom() + EDGE - top).ceil() as u32;
        let mut pixels = Pixmap::new(width, height)?;
        let moved = Transform::from_translate(-left, -top);
        resvg::render(&tree, moved, &mut pixels.as_mut());
        Some(Self {
            pixels,
            above: -top as i32,
            has_boxes: font.is_short.load(Ordering::Relaxed),
        })
    }
}

/// Names come from the user, and may hold what means something else in SVG.
fn safe(text: &str) -> String {
    let mut safe = String::new();
    for c in text.chars() {
        match c {
            '&' => safe += "&amp;",
            '<' => safe += "&lt;",
            // It would end a part of the file after "]]".
            '>' => safe += "&gt;",
            // XML has no way to hold these.
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => safe.push(' '),
            c => safe.push(c),
        }
    }
    safe
}

/// DejaVu Sans, which comes with the program, so that every computer draws the same.
#[derive(Default)]
struct OneFont {
    is_short: AtomicBool,
}

impl FontResolver for OneFont {
    fn select_font(&self, _: &Font) -> Option<FontKey> {
        Some(FontKey(0))
    }

    fn select_fallback(&self, _: char, _: &Font, _: &[FontKey]) -> Option<FontKey> {
        self.is_short.store(true, Ordering::Relaxed);
        None
    }

    fn load(&self, _: FontKey) -> Option<FontData> {
        Some(FontData::new(dejavu::sans::regular(), 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_name_can_be_drawn() {
        let line = |text: &str| Line::new(text, 16.0).unwrap();
        let plain = line("Ball");
        assert!(!plain.has_boxes && plain.above > 10);
        assert!((30..60).contains(&plain.pixels.width()));
        // Longer than the start of it, so nothing is taken for a sign of SVG.
        for name in [
            "Ball <b>&amp;",
            "Ball\u{0}\u{1f}. \"x\" & 'y'",
            "Ball ]]> here",
        ] {
            let named = line(name);
            assert!(named.pixels.width() > 2 * plain.pixels.width(), "{name}");
            assert!(!named.has_boxes, "{name}");
        }
        assert!(line("Ball 球").has_boxes);
        assert!(Line::new("", 16.0).is_none());
    }
}
