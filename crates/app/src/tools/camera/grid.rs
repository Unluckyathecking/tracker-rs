//! Squares that are even in reality, drawn over the picture as the camera sees them.

use super::Canvas;
use crate::model::Corrected;
use eframe::egui::{Color32, Rect, Shape, Stroke, vec2};
use tracker_core::calibration::Mapping;
use tracker_core::geom::Point;
use tracker_core::measure::is_in_view;

/// Lines to each side of where the grid starts.
const REACH: i32 = 18;
/// Places along a line for each square, which show a bend.
const FINE: i32 = 3;

/// The parts of a line that can be seen. Past the horizon of a tilted plane, and further out
/// than a lens can show, there are still numbers, but of nowhere.
fn seen(mapping: &Mapping, places: impl Iterator<Item = Point>, inside: Rect) -> Vec<Vec<Point>> {
    let mut parts = vec![Vec::new()];
    for place in places {
        let at = mapping.to_pixel(place);
        let is_seen = inside.contains(eframe::egui::pos2(at.x as f32, at.y as f32))
            && is_in_view(mapping, at)
            && mapping.to_world(at).distance(place) < 1e-3 * (1.0 + place.length());
        match parts.last_mut() {
            Some(part) if is_seen => part.push(at),
            Some(part) if !part.is_empty() => parts.push(Vec::new()),
            _ => {}
        }
    }
    parts.retain(|part| part.len() > 1);
    parts
}

/// Every line of the grid, in the video's pixels.
fn lines(found: &Corrected, inside: Rect) -> Vec<Vec<Point>> {
    let along = |k: i32| f64::from(k) * found.square / f64::from(FINE);
    let mut lines = Vec::new();
    for k in -REACH..=REACH {
        let fixed = along(k * FINE);
        let run = -REACH * FINE..=REACH * FINE;
        let upright = run.clone().map(|j| Point::new(fixed, along(j)));
        lines.extend(seen(&found.mapping, upright, inside));
        let level = run.map(|j| Point::new(along(j), fixed));
        lines.extend(seen(&found.mapping, level, inside));
    }
    lines
}

pub fn paint(canvas: &Canvas<'_>, found: &Corrected) {
    let (size, zoom) = (canvas.painter().clip_rect().size(), canvas.scale());
    // So far outside that lines still reach the sides of the picture.
    let whole = Rect::from_min_size(Default::default(), size / zoom);
    let inside = whole.expand2(vec2(0.2 * whole.width(), 0.2 * whole.height()));
    let painter = canvas.painter();
    let edge = Stroke::new(2.5, Color32::from_black_alpha(90));
    let line = Stroke::new(1.0, Color32::from_white_alpha(190));
    let lines: Vec<_> = lines(found, inside)
        .into_iter()
        .map(|part| part.into_iter().map(|at| canvas.to_screen(at)).collect())
        .collect::<Vec<Vec<_>>>();
    for part in &lines {
        painter.add(Shape::line(part.clone(), edge));
    }
    for part in lines {
        painter.add(Shape::line(part, line));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Unit;
    use crate::model::testing::session;
    use eframe::egui::pos2;

    fn picture() -> Rect {
        Rect::from_min_max(pos2(0.0, 0.0), pos2(640.0, 480.0))
    }

    /// The floor of a room, with its horizon at a quarter of the height.
    fn floor(x: f64, far: f64) -> Point {
        Point::new(320.0 + 300.0 * x / far, 120.0 + 400.0 / far)
    }

    #[test]
    fn a_line_ends_at_the_horizon() {
        let corners = [(-1.0, 2.0), (1.0, 2.0), (1.0, 4.0), (-1.0, 4.0)];
        let corners = corners.map(|(x, far)| floor(x, far));
        let session = session();
        let found = session.straightened(corners, (2.0, 2.0), Unit::Metres);
        let lines = lines(&found.unwrap(), picture());
        assert!(lines.len() > 12, "{}", lines.len());
        for at in lines.iter().flatten() {
            assert!(at.y > 121.0, "{at:?}");
        }
        // One runs along each side of the rectangle.
        let close = |a: Point, b: Point| a.distance(b) < 1e-3;
        for (a, b) in [(0, 1), (1, 2), (2, 3), (3, 0)] {
            let has = |line: &Vec<Point>| {
                let on = |corner: usize| line.iter().any(|at| close(*at, corners[corner]));
                on(a) && on(b)
            };
            assert!(lines.iter().any(has), "{a} to {b}");
        }
    }

    #[test]
    fn a_bulging_lens_bends_the_lines_but_not_through_the_middle() {
        let session = session();
        let points = [
            (60.0, 60.0),
            (190.0, 48.0),
            (320.0, 44.0),
            (450.0, 48.0),
            (580.0, 60.0),
        ];
        let found = session.unbent(&points.map(|(x, y)| Point::new(x, y)));
        let bend = |line: &Vec<Point>| {
            let (first, last) = (line[0], line[line.len() - 1]);
            let (middle, way) = (line[line.len() / 2] - first, last - first);
            (middle.x * way.y - middle.y * way.x).abs() / way.length()
        };
        let lines = lines(&found.unwrap(), picture());
        let bends: Vec<f64> = lines.iter().map(bend).collect();
        assert!(bends.iter().any(|bend| *bend > 10.0), "{bends:?}");
        assert!(bends.iter().filter(|bend| **bend < 1e-6).count() >= 2);
    }
}
