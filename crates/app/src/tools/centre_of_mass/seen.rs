//! The centre of mass and its path, drawn on the video.

use super::work::{Found, Place};
use crate::model::{Aim, Session};
use crate::ui::Canvas;
use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, Vec2, epaint::PathStroke};
use tracker_core::calibration::Mapping;
use tracker_core::geom::Point;

const NAME: &str = "Centre of mass";
const EDGE: Color32 = Color32::from_black_alpha(170);

fn pixel(mapping: &Mapping, place: &Place) -> Option<Point> {
    let at = place.state.position;
    let place = Point::new(at.x.value, at.y.value);
    let pixel = mapping.to_pixel(place);
    // Beyond the horizon of a surface seen at an angle, it comes back as another place.
    let back = mapping.to_world(pixel);
    let is_same = back.distance(place) <= 1e-3 * place.length().max(1e-6);
    (pixel.is_finite() && is_same).then_some(pixel)
}

pub fn paint(canvas: &Canvas<'_>, session: &Session, found: &Found) {
    let Ok(mapping) = session.project().mapping() else {
        return;
    };
    let painter = canvas.painter();
    let width = if canvas.is_active { 2.0 } else { 1.3 };
    let on_screen = |place: &Place| Some(canvas.to_screen(pixel(&mapping, place)?));
    let places: Vec<(&Place, Option<Pos2>)> = found
        .places
        .iter()
        .map(|place| (place, on_screen(place)))
        .collect();
    // All of the edge first, or it would lie over the line.
    for (more, colour) in [(2.0, EDGE), (0.0, Color32::WHITE)] {
        let stroke = Stroke::new(width + more, colour);
        for pair in places.windows(2) {
            if let [(_, Some(from)), (next, Some(to))] = pair
                && next.is_joined
            {
                painter.line_segment([*from, *to], stroke);
            }
        }
        for (place, at) in &places {
            match at {
                Some(at) if place.to_check => triangle(&painter, *at, 5.0, stroke),
                Some(at) => {
                    painter.circle_filled(*at, width + 0.5 * more, colour);
                }
                None => {}
            }
        }
    }
    // While the next click means a place, it must not lie over that place.
    if !matches!(session.aim(), Aim::Nothing | Aim::InHand) {
        return;
    }
    let now = canvas.frame.and_then(|frame| found.at(frame));
    let Some((place, at)) = now.and_then(|place| Some((place, pixel(&mapping, place)?))) else {
        return;
    };
    let middle = canvas.to_screen(at);
    // The name of something out of the picture would seem to be that of an object.
    if !painter.clip_rect().contains(middle) {
        return;
    }
    quartered(&painter, middle, 7.0);
    if place.to_check {
        for (width, colour) in [(4.0, EDGE), (2.0, Color32::WHITE)] {
            triangle(&painter, middle, 17.0, Stroke::new(width, colour));
        }
        canvas.label(at, &format!("{NAME}, to check"));
    } else {
        canvas.label(at, NAME);
    }
}

/// As for the points that are to be checked.
fn triangle(painter: &Painter, at: Pos2, radius: f32, stroke: Stroke) {
    let corners = [-90.0_f32, 30.0, 150.0].map(|a| at + radius * Vec2::angled(a.to_radians()));
    painter.add(Shape::closed_line(corners.to_vec(), stroke));
}

/// The sign that drawings have for a centre of mass: a circle with two dark quarters.
fn quartered(painter: &Painter, middle: Pos2, radius: f32) {
    const STEPS: usize = 8;
    painter.circle(middle, radius, Color32::WHITE, Stroke::new(4.0, EDGE));
    for start in [0.0, std::f32::consts::PI] {
        let turn = |k: usize| start + std::f32::consts::FRAC_PI_2 * k as f32 / STEPS as f32;
        let edge = (0..=STEPS).map(|k| middle + radius * Vec2::angled(turn(k)));
        let quarter = [middle].into_iter().chain(edge).collect();
        painter.add(Shape::convex_polygon(
            quarter,
            Color32::BLACK,
            PathStroke::NONE,
        ));
    }
    painter.circle_stroke(middle, radius, Stroke::new(1.5, Color32::WHITE));
}
