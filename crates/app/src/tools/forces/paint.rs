//! The arrows on the video.

use super::plane::{Shown, View};
use crate::ui::Canvas;
use eframe::egui::{Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};
use tracker_core::geom::Point;

const EDGE: Color32 = Color32::from_black_alpha(170);

pub const SUM: Color32 = Color32::WHITE;

/// How far a handle is from the tip that it moves, in points. On the tip it would hide it.
pub const BEYOND: f32 = 13.0;

/// Light ones that differ in brightness as well, for people who see some colours alike. All
/// have dark edges, so they are the same in the light and the dark look, as the video is.
/// The names tell them apart without any colour. None is one that the arrows of the measured
/// motion have, as both can be on the video.
pub fn colour(number: u32) -> Color32 {
    const ALL: [Color32; 6] = [
        Color32::from_rgb(0x5F, 0xD6, 0xA6),
        Color32::from_rgb(0xBE, 0xA2, 0xFF),
        Color32::from_rgb(0xC3, 0xEA, 0x5A),
        Color32::from_rgb(0xFF, 0x7F, 0x7F),
        Color32::from_rgb(0x3F, 0xE0, 0xE6),
        Color32::from_rgb(0xDD, 0xBB, 0x8E),
    ];
    ALL[(number.max(1) - 1) as usize % ALL.len()]
}

/// A line that ends in a head, with dark edges.
fn arrow(painter: &Painter, points: &[Pos2], width: f32, colour: Color32) {
    let [.., before, tip] = points else { return };
    let length: f32 = points.windows(2).map(|p| p[0].distance(p[1])).sum();
    if length < 1.0 {
        return;
    }
    let way = (*tip - *before).normalized();
    // A short arrow has a smaller head, or it would be nothing but head.
    let head = (3.0 * width + 3.0).min(0.6 * length);
    let base = *tip - way * head;
    let side = way.rot90() * (0.45 * head);
    let corners = vec![*tip, base + side, base - side];
    // The line stops inside the head, so that it does not blunt the tip.
    let mut shaft = points.to_vec();
    while shaft.len() > 1 && shaft[shaft.len() - 1].distance(*tip) < head {
        shaft.pop();
    }
    shaft.push(base + way * (0.2 * head));
    painter.add(Shape::line(shaft.clone(), Stroke::new(width + 2.0, EDGE)));
    let edge = Stroke::new(2.0, EDGE);
    painter.add(Shape::closed_line(corners.clone(), edge));
    painter.add(Shape::line(shaft, Stroke::new(width, colour)));
    painter.add(Shape::convex_polygon(corners, colour, Stroke::NONE));
}

/// A small one for the panel, on a dark plate as light colours do not show on a light one.
pub fn sample(painter: &Painter, room: Rect, colour: Color32) {
    painter.rect_filled(room, 4.0, Color32::from_black_alpha(190));
    let side = vec2(4.0, 0.0);
    let ends = [room.left_center() + side, room.right_center() - side];
    arrow(painter, &ends, 2.5, colour);
}

/// The first letters of a long name.
fn short(name: &str) -> String {
    const MOST: usize = 16;
    if name.chars().count() <= MOST {
        return name.into();
    }
    let first: String = name.chars().take(MOST - 1).collect();
    format!("{}…", first.trim_end())
}

/// What the names keep clear of, each with how much it matters.
type Taken = Vec<(Rect, f32)>;

/// A name on a dark plate beside a tip, inside the picture and as clear of the rest as can
/// be.
fn name(
    painter: &Painter,
    tip: Pos2,
    ahead: Vec2,
    text: &str,
    look: (f32, Color32),
    taken: &mut Taken,
) {
    let (gap, colour) = look;
    let text = painter.layout_no_wrap(short(text), FontId::proportional(13.0), colour);
    let size = text.size() + vec2(8.0, 2.0);
    let room = painter.clip_rect().shrink(2.0).shrink2(size / 2.0);
    let inside = |at: Pos2| {
        let at = at.clamp(room.min, room.max.max(room.min));
        Rect::from_center_size(at, size)
    };
    // How far its middle has to be for its edge to be `gap` away.
    let clear = |way: Vec2, gap: f32| {
        let reach = (size.x / 2.0 / way.x.abs()).min(size.y / 2.0 / way.y.abs());
        way * (gap + reach)
    };
    let cost = |plate: Rect| -> f32 {
        let shared = taken.iter().map(|(other, weight)| {
            let both = plate.intersect(*other);
            if both.is_positive() {
                both.area() * weight
            } else {
                0.0
            }
        });
        shared.sum()
    };
    let mut best = (f32::INFINITY, Rect::NOTHING);
    for farther in [0.0, 14.0, 28.0] {
        for turn in [0.0_f32, 0.6, -0.6, 1.2, -1.2, 1.8, -1.8, 2.4, -2.4] {
            let (sin, cos) = turn.sin_cos();
            let way = vec2(ahead.x * cos - ahead.y * sin, ahead.x * sin + ahead.y * cos);
            let plate = inside(tip + clear(way, gap + farther));
            // Near its own tip, unless that hides much.
            let cost = cost(plate) + 4.0 * farther + 10.0 * turn.abs();
            if cost < best.0 {
                best = (cost, plate);
            }
        }
    }
    let plate = best.1;
    painter.rect_filled(plate, 4.0, Color32::from_black_alpha(190));
    painter.galley(plate.min + vec2(4.0, 1.0), text, colour);
    taken.push((plate, 10.0));
}

/// The tip of a way on the screen, and which way it points there.
pub fn tip(way: &[Pos2]) -> Option<(Pos2, Vec2)> {
    let [.., before, tip] = way else { return None };
    Some((*tip, (*tip - *before).normalized()))
}

pub fn on_screen(canvas: &Canvas<'_>, way: &[Point]) -> Vec<Pos2> {
    way.iter().map(|at| canvas.to_screen(*at)).collect()
}

/// An arrow that is still being drawn.
pub fn draft(canvas: &Canvas<'_>, from: Point, to: Point) {
    let ends = [canvas.to_screen(from), canvas.to_screen(to)];
    arrow(&canvas.painter(), &ends, 3.0, canvas.colour());
}

pub fn all(canvas: &Canvas<'_>, view: &View) {
    let painter = canvas.painter();
    let width = if canvas.is_active { 3.5 } else { 2.5 };
    let sum = view.sum_way.as_ref().filter(|_| view.shows_sum());
    let sum = sum.map(|way| on_screen(canvas, way));
    // Under the others and wider, so that both show where one of them points the same way.
    if let Some(way) = &sum {
        arrow(&painter, way, width + 3.5, SUM);
    }
    let drawn = |one: &Shown| Some((one.force.clone(), on_screen(canvas, one.way.as_ref()?)));
    let mut arrows: Vec<_> = view.shown.iter().filter_map(drawn).collect();
    // The shorter ones on top, as a longer one would hide them.
    arrows.sort_by(|(a, _), (b, _)| b.size.total_cmp(&a.size));
    for (force, way) in &arrows {
        arrow(&painter, way, width, colour(force.number));
    }
    let gap = if canvas.is_active { BEYOND + 9.0 } else { 4.0 };
    // Rather over a line than over a tip or a handle.
    let mut taken = Taken::new();
    for way in arrows.iter().map(|(_, way)| way).chain(&sum) {
        for pair in way.windows(2) {
            let steps = (pair[0].distance(pair[1]) / 6.0).ceil().clamp(1.0, 200.0);
            let place = |n: usize| pair[0].lerp(pair[1], n as f32 / steps);
            let along = (0..=steps as usize).map(place);
            taken.extend(along.map(|at| (Rect::from_center_size(at, Vec2::splat(6.0)), 1.0)));
        }
        if let Some((at, ahead)) = tip(way) {
            let handle = at + ahead * if canvas.is_active { BEYOND } else { 0.0 };
            taken.push((Rect::from_center_size(handle, Vec2::splat(18.0)), 10.0));
        }
    }
    for (force, way) in &arrows {
        if let Some((at, ahead)) = tip(way) {
            let look = (gap, colour(force.number));
            name(&painter, at, ahead, &force.name, look, &mut taken);
        }
    }
    if let Some((at, ahead)) = sum.as_deref().and_then(tip) {
        name(&painter, at, ahead, "Sum", (6.0, SUM), &mut taken);
    }
}
