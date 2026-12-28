//! What a person has drawn on the clip, as the window shows it.

use super::Film;
use super::letters::Line;
use super::overlay::Pen;
use crate::drawing::{Drawing, LETTERS, PLATE_STRENGTH, Plate, WIDTH, unit, unit_that_fits};
use crate::geom::Point;

pub struct Drawings<'a> {
    ready: Vec<Ready<'a>>,
    unit: f64,
}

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
        Self {
            ready: ready.collect(),
            unit,
        }
    }

    /// The plates that are in the film at any time.
    pub fn plates(&self, film: &Film) -> Vec<Plate> {
        let is_shown = |ready: &&Ready<'_>| {
            let has = |frame: usize| film.range.uses(frame) && ready.drawing.when.has(frame);
            (film.range.start..=film.range.end).any(has)
        };
        let shown = self.ready.iter().filter(is_shown);
        shown
            .filter_map(|ready| Some(ready.words.as_ref()?.1))
            .collect()
    }

    /// Whether some letters are not in the font.
    pub fn have_boxes(&self) -> bool {
        let mut words = self.ready.iter().filter_map(|ready| ready.words.as_ref());
        words.any(|(line, _)| line.has_boxes)
    }

    pub fn draw(&self, pen: &mut Pen<'_>, index: usize) {
        // The rest does not get as small on a small picture.
        let others = std::mem::replace(&mut pen.unit, self.unit);
        for ready in self.ready.iter().filter(|r| r.drawing.when.has(index)) {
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
        pen.unit = others;
    }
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
