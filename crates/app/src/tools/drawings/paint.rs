//! The drawings on the video. What a saved video draws comes from the same places and sizes
//! in the core.

use crate::ui::Canvas;
use eframe::egui::{Color32, FontId, Rect, Shape, Stroke, pos2, vec2};
use tracker_core::drawing::{
    Colour, Drawing, EDGE, EDGE_STRENGTH, LETTERS, PLATE_STRENGTH, Plate, UNITS, WIDTH,
    unit_that_fits,
};
use tracker_core::geom::Point;

/// Where a drawing is, in pixels of the video.
pub struct Place {
    pub number: u32,
    lines: Vec<Vec<Point>>,
    /// Two corners of the plate under words.
    plate: Option<[Point; 2]>,
}

impl Place {
    pub fn is_on_plate(&self, at: Point) -> bool {
        self.plate
            .is_some_and(|[a, b]| (a.x..=b.x).contains(&at.x) && (a.y..=b.y).contains(&at.y))
    }

    /// How far a place is from the nearest line.
    pub fn distance(&self, at: Point) -> f64 {
        let pieces = self.lines.iter().flat_map(|line| line.windows(2));
        let distances = pieces.map(|piece| from_piece(at, piece[0], piece[1]));
        distances.fold(f64::INFINITY, f64::min)
    }

    /// Where words can be taken hold of.
    pub fn hold(&self) -> Option<Point> {
        self.plate.map(|[a, b]| Point::new(a.x, 0.5 * (a.y + b.y)))
    }
}

fn from_piece(at: Point, a: Point, b: Point) -> f64 {
    let (along, to) = (b - a, at - a);
    let length = along.x * along.x + along.y * along.y;
    let part = if length > 0.0 {
        ((to.x * along.x + to.y * along.y) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    at.distance(a + along * part)
}

pub fn colour(colour: Colour) -> Color32 {
    let [red, green, blue] = colour.rgb();
    Color32::from_rgb(red, green, blue)
}

/// Points on the screen for each unit. Letters have to be large enough to read in a small
/// window, and must not fill an enlarged picture.
fn unit(canvas: &Canvas<'_>, size: Point) -> f64 {
    (size.x.min(size.y) * f64::from(canvas.scale()) / UNITS).clamp(0.75, 2.0)
}

/// Draw it on a video of this size, and say where it is.
pub fn draw(canvas: &Canvas<'_>, drawing: &Drawing, size: Point, strength: f32) -> Place {
    let unit = unit(canvas, size);
    let scale = f64::from(canvas.scale());
    let painter = canvas.painter();
    let ink = colour(drawing.colour).gamma_multiply(strength);
    let dark = |alpha: u8| Color32::from_black_alpha(alpha).gamma_multiply(strength);
    // In points, from the corner of the picture.
    let lines = drawing.figure.lines(|p| p * scale, unit);
    let on_screen = |p: &Point| canvas.to_screen(*p * (1.0 / scale));
    for (width, colour) in [(WIDTH + 2.0 * EDGE, dark(EDGE_STRENGTH)), (WIDTH, ink)] {
        let stroke = Stroke::new((width * unit) as f32, colour);
        for line in &lines {
            let mut line: Vec<_> = line.iter().map(on_screen).collect();
            // One that comes back to where it began has no ends, which would show.
            painter.add(if line.len() > 2 && line.first() == line.last() {
                line.pop();
                Shape::closed_line(line, stroke)
            } else {
                Shape::line(line, stroke)
            });
        }
    }
    let plate = drawing.figure.words().map(|words| {
        let lay = |unit: f64| {
            let font = FontId::proportional((LETTERS * unit) as f32);
            painter.layout_no_wrap(words.into(), font, ink)
        };
        let picture = size * scale;
        let fits = unit_that_fits(f64::from(lay(unit).size().x), unit, picture.x);
        let laid = lay(fits);
        let at = drawing.figure.places()[0] * scale;
        let plate = Plate::new(at, f64::from(laid.size().x), fits, picture);
        let on = Rect::from_min_size(
            on_screen(&plate.corner),
            vec2(plate.size.x as f32, plate.size.y as f32),
        );
        painter.rect_filled(on, 0.0, dark(PLATE_STRENGTH));
        let left = on_screen(&plate.words);
        painter.galley(pos2(left.x, left.y - 0.5 * laid.size().y), laid, ink);
        [plate.corner, plate.corner + plate.size].map(|p| p * (1.0 / scale))
    });
    let in_video = |line: Vec<Point>| line.into_iter().map(|p| p * (1.0 / scale)).collect();
    Place {
        number: drawing.number,
        lines: lines.into_iter().map(in_video).collect(),
        plate,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distance_is_that_to_the_nearest_part() {
        let corner = |x: f64, y: f64| Point::new(x, y);
        let place = Place {
            number: 1,
            lines: vec![vec![
                corner(0.0, 0.0),
                corner(10.0, 0.0),
                corner(10.0, 10.0),
            ]],
            plate: Some([corner(20.0, 20.0), corner(30.0, 24.0)]),
        };
        assert_eq!(place.distance(corner(5.0, 3.0)), 3.0);
        assert_eq!(place.distance(corner(13.0, 14.0)), 5.0);
        assert_eq!(place.distance(corner(-2.0, 0.0)), 2.0);
        assert!(place.is_on_plate(corner(25.0, 21.0)));
        assert!(!place.is_on_plate(corner(25.0, 25.0)));
        assert_eq!(place.hold(), Some(corner(20.0, 22.0)));
        assert_eq!(
            from_piece(corner(3.0, 4.0), corner(0.0, 0.0), corner(0.0, 0.0)),
            5.0
        );
    }
}
