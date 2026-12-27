//! What a person has drawn on the clip, as the window shows it.

use super::Film;
use super::letters::Line;
use super::overlay::Pen;
use crate::drawing::{Drawing, LETTERS, PLATE_STRENGTH, Plate, UNITS, WIDTH, unit_that_fits};
use crate::geom::Point;

pub struct Drawings<'a>(Vec<Ready<'a>>);

/// All that does not change from one picture to the next.
struct Ready<'a> {
    drawing: &'a Drawing,
    lines: Vec<Vec<Point>>,
    words: Option<(Line, Plate)>,
}

impl<'a> Drawings<'a> {
    /// For a picture of this size, with `scale` pixels for each of the clip, across and down.
    pub fn new(film: &'a Film, size: Point, scale: Point) -> Self {
        let unit = unit(size);
        let placed = |p: Point| Point::new(p.x * scale.x, p.y * scale.y);
        let ready = film.drawings.iter().map(|drawing| Ready {
            drawing,
            lines: drawing.figure.lines(placed, unit),
            words: words(drawing, placed(drawing.figure.places()[0]), unit, size),
        });
        Self(ready.collect())
    }

    /// Whether some letters are not in the font.
    pub fn have_boxes(&self) -> bool {
        let mut words = self.0.iter().filter_map(|ready| ready.words.as_ref());
        words.any(|(line, _)| line.has_boxes)
    }

    pub fn draw(&self, pen: &mut Pen<'_>, index: usize) {
        for ready in self.0.iter().filter(|r| r.drawing.when.has(index)) {
            let lines: Vec<&[Point]> = ready.lines.iter().map(|line| &line[..]).collect();
            pen.lines(&lines, WIDTH, ready.drawing.colour.rgb());
            if let Some((line, plate)) = &ready.words {
                let Plate { corner, size, .. } = *plate;
                pen.plate(corner, size, PLATE_STRENGTH);
                // The letters stand on a line a little below the middle.
                let foot = plate.words.y + 0.36 * plate.size.y * LETTERS / 24.0;
                pen.put(
                    line,
                    Point::new(plate.words.x, foot - f64::from(line.above)),
                );
            }
        }
    }
}

/// Pixels for each unit, as for all else that is drawn.
pub fn unit(size: Point) -> f64 {
    (size.x.min(size.y) / UNITS).max(0.75)
}

fn words(drawing: &Drawing, at: Point, unit: f64, picture: Point) -> Option<(Line, Plate)> {
    let words = drawing.figure.words()?;
    let line = |unit: f64| Line::coloured(words, (LETTERS * unit) as f32, drawing.colour.rgb());
    let width = |line: &Line| f64::from(line.pixels.width());
    let first = line(unit)?;
    let fits = unit_that_fits(width(&first), unit, picture.x);
    let line = if fits < unit { line(fits)? } else { first };
    let plate = Plate::new(at, width(&line), fits, picture);
    Some((line, plate))
}
