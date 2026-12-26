//! What is drawn on the video.

use crate::person::Person;
use eframe::egui::{Color32, Pos2, Rect, Shape, Vec2};

/// The frames whose points of an object, by its place, are drawn on the video filled
/// in, or else empty in the middle. A place to check has a hollow triangle, and counts as
/// filled in, as only a point that is used can be one.
pub fn points(person: &Person<'_>, object: usize, is_filled: bool) -> Vec<usize> {
    let shapes = &person.window.output().shapes;
    // The middle is drawn after the edge.
    let fill = |at: Pos2| {
        let small = shapes.iter().rev().filter_map(|shape| match &shape.shape {
            Shape::Circle(dot) if dot.radius < 3.0 => Some((dot.center, dot.fill)),
            Shape::Path(path) if path.closed && path.points.len() == 4 => {
                Some((Rect::from_points(&path.points).center(), path.fill))
            }
            Shape::Path(path)
                if path.closed && path.points.len() == 3 && path.fill == Color32::TRANSPARENT =>
            {
                let corners = path.points.iter();
                let sum = corners.fold(Vec2::ZERO, |sum, at| sum + at.to_vec2());
                Some(((sum / 3.0).to_pos2(), path.fill))
            }
            _ => None,
        });
        let mut there = small.filter(|(middle, _)| middle.distance(at) < 0.5);
        there.next().map(|(_, fill)| fill)
    };
    let marks = person.session().project().objects[object].marks.iter();
    let drawn = marks.filter(|(_, mark)| {
        let fill = fill(person.on_screen(mark.pixel));
        fill.is_some_and(|fill| (fill != Color32::WHITE) == is_filled)
    });
    drawn.map(|(frame, _)| *frame).collect()
}
