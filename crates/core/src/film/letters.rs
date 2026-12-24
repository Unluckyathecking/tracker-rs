//! Text as outlines, from the fonts that the window uses.

use epaint_default_fonts::{HACK_REGULAR, UBUNTU_LIGHT};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use tiny_skia::{Path, PathBuilder};

/// Fonts to look in, in order.
pub struct Letters(Vec<FontRef<'static>>);

/// A line of text that starts at 0, 0 and stands on the line below that.
pub struct Text {
    /// `None` if there is nothing to see.
    pub path: Option<Path>,
    pub width: f32,
}

impl Letters {
    pub fn new() -> Self {
        let fonts = [UBUNTU_LIGHT, HACK_REGULAR].into_iter();
        Self(fonts.filter_map(|font| FontRef::new(font).ok()).collect())
    }

    /// Whether there is a shape for every character. Those without one get a box.
    pub fn have(&self, text: &str) -> bool {
        text.chars().all(|c| self.find(c).is_some())
    }

    fn find(&self, c: char) -> Option<(&FontRef<'static>, GlyphId)> {
        self.0.iter().find_map(|font| {
            let glyph = font.charmap().map(c)?;
            (glyph != GlyphId::NOTDEF).then_some((font, glyph))
        })
    }

    /// Lay out one line, `size` pixels high.
    pub fn line(&self, text: &str, size: f32) -> Text {
        let mut pen = Pen::default();
        let size = Size::new(size);
        for c in text.chars() {
            let missing = || Some((self.0.first()?, GlyphId::NOTDEF));
            let Some((font, glyph)) = self.find(c).or_else(missing) else {
                continue;
            };
            if let Some(outline) = font.outline_glyphs().get(glyph) {
                let settings = DrawSettings::unhinted(size, LocationRef::default());
                // A shape that cannot be drawn leaves a gap.
                let _ = outline.draw(settings, &mut pen);
            }
            let metrics = font.glyph_metrics(size, LocationRef::default());
            pen.x += metrics.advance_width(glyph).unwrap_or_default();
        }
        Text {
            path: pen.to.finish(),
            width: pen.x,
        }
    }
}

/// Puts letters side by side. Fonts count upwards and pictures down.
#[derive(Default)]
struct Pen {
    to: PathBuilder,
    x: f32,
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.to.move_to(self.x + x, -y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.to.line_to(self.x + x, -y);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.to.quad_to(self.x + cx, -cy, self.x + x, -y);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let left = self.x;
        self.to
            .cubic_to(left + ax, -ay, left + bx, -by, left + x, -y);
    }

    fn close(&mut self) {
        self.to.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_of_many_alphabets_have_shapes() {
        let letters = Letters::new();
        for text in ["Ball 2 (left)", "é ß ø", "Мяч", "μπάλα", "−0.125 s"] {
            assert!(letters.have(text), "{text}");
            let line = letters.line(text, 20.0);
            let bounds = line.path.unwrap().bounds();
            // On the line, about as high as asked, and as wide as it says.
            assert!((8.0..20.0).contains(&-bounds.top()), "{text}: {bounds:?}");
            assert!((-1.0..6.0).contains(&bounds.bottom()), "{text}: {bounds:?}");
            assert!((line.width - bounds.right()).abs() < 4.0, "{text}");
        }
        assert!(!letters.have("球"));
        assert!(letters.line("球", 20.0).path.is_some());
        assert!(letters.line(" ", 20.0).path.is_none());
    }
}
