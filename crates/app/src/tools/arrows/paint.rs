//! The arrows on the video.

use super::model::Kind;
use super::work::{Arrow, Drawn, Here};
use crate::ui::{Canvas, dashed};
use eframe::egui::{Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};

/// Between arrows that would lie on top of each other, in points.
const APART: f32 = 11.0;

/// Arrows that turn by less than this from each other, in radians, count as one direction.
const ALIKE: f32 = 0.2;

const EDGE: Color32 = Color32::from_black_alpha(170);

/// Chosen to be told apart with the common kinds of colour blindness. All have dark edges,
/// so they are the same in the light and the dark look, as the video is. The letters tell
/// them apart without any colour.
pub fn colour(kind: Kind) -> Color32 {
    match kind {
        Kind::Velocity => Color32::from_rgb(0x7C, 0xCB, 0xFF),
        Kind::Acceleration => Color32::from_rgb(0xFF, 0x8A, 0x4D),
        Kind::Momentum => Color32::from_rgb(0xF5, 0xE6, 0x5C),
        Kind::Force => Color32::from_rgb(0xF2, 0x9A, 0xD0),
    }
}

#[derive(Clone, Copy)]
struct Look {
    width: f32,
    head: f32,
    strength: f32,
    /// How strong its dark edge is. Edges of many faint arrows would add up to a dark cloud.
    edge: f32,
}

/// A line that ends in a head, with dark edges.
fn arrow(painter: &Painter, points: &[Pos2], look: Look, colour: Color32) {
    let [.., before, tip] = points else { return };
    let length: f32 = points.windows(2).map(|p| p[0].distance(p[1])).sum();
    if length < 1.0 {
        return;
    }
    let way = (*tip - *before).normalized();
    // A short arrow has a smaller head, or it would be nothing but head.
    let head = look.head.min(0.6 * length);
    let base = *tip - way * head;
    let side = way.rot90() * (0.42 * head);
    let corners = vec![*tip, base + side, base - side];
    // The line stops inside the head, so that it does not blunt the tip.
    let mut shaft: Vec<Pos2> = points.to_vec();
    while shaft.len() > 1 && shaft[shaft.len() - 1].distance(*tip) < head {
        shaft.pop();
    }
    shaft.push(base + way * (0.2 * head));
    let faded = colour.gamma_multiply(look.strength);
    let edge = EDGE.gamma_multiply(look.edge);
    let dark = Stroke::new(look.width + 2.0, edge);
    painter.add(Shape::line(shaft.clone(), dark));
    painter.add(Shape::closed_line(corners.clone(), Stroke::new(2.0, edge)));
    painter.add(Shape::line(shaft, Stroke::new(look.width, faded)));
    painter.add(Shape::convex_polygon(corners, faded, Stroke::NONE));
}

/// A small one for the panel, which has the colour of those on the video.
pub fn sample(painter: &Painter, room: Rect, kind: Kind) {
    let look = Look {
        width: 3.0,
        head: 9.0,
        strength: 1.0,
        edge: 1.0,
    };
    let ends = [
        room.left_center() + vec2(2.0, 0.0),
        room.right_center() - vec2(2.0, 0.0),
    ];
    arrow(painter, &ends, look, colour(kind));
}

/// A letter on a dark plate, kept inside the picture. Returns where it is.
fn letter(painter: &Painter, at: Pos2, text: &str, colour: Color32, taken: &[Rect]) -> Rect {
    let text = painter.layout_no_wrap(text.into(), FontId::proportional(14.0), colour);
    let size = text.size() + vec2(8.0, 2.0);
    let room = painter.clip_rect().shrink(2.0);
    let inside = |at: Pos2| {
        let middle = room.shrink2(size / 2.0);
        Rect::from_center_size(at.clamp(middle.min, middle.max.max(middle.min)), size)
    };
    let hits = |plate: &Rect| taken.iter().any(|other| other.intersects(*plate));
    // The next free place beside it, to the right or to the left.
    let step = size.x + 2.0;
    let places = [0.0, 1.0, -1.0, 2.0, -2.0, 3.0].map(|n| inside(at + vec2(n * step, 0.0)));
    let plate = places.into_iter().find(|p| !hits(p)).unwrap_or(places[0]);
    painter.rect_filled(plate, 4.0, Color32::from_black_alpha(190));
    painter.galley(plate.min + vec2(4.0, 1.0), text, colour);
    plate
}

/// How far to the side each arrow goes, so that none hides another.
fn aside(arrows: &[(&Arrow, Vec<Pos2>)]) -> Vec<Vec2> {
    let ways: Vec<Vec2> = arrows
        .iter()
        .map(|(_, way)| match way[..] {
            [from, .., to] => to - from,
            _ => Vec2::ZERO,
        })
        .collect();
    let mut all = Vec::new();
    for (n, way) in ways.iter().enumerate() {
        let is_alike = |other: &&Vec2| {
            let (cross, along) = (way.x * other.y - way.y * other.x, way.dot(**other));
            along > 0.0 && cross.abs().atan2(along) < ALIKE
        };
        let before = ways[..n].iter().filter(is_alike).count();
        // To one side and to the other, and then farther out.
        let lane = before.div_ceil(2) as f32 * if before % 2 == 1 { 1.0 } else { -1.0 };
        all.push(way.normalized().rot90() * (lane * APART));
    }
    all
}

/// An arrow as it is on the screen, and how far it was moved to the side.
struct Shaft<'a> {
    what: &'a Arrow,
    way: Vec<Pos2>,
    aside: Vec2,
}

/// The arrows of a point, and nothing for those that cannot be drawn.
fn shafts<'a>(canvas: &Canvas<'_>, here: &'a Here) -> Vec<Shaft<'a>> {
    let arrows = here.arrows.iter().filter_map(|arrow| match &arrow.drawn {
        Drawn::Arrow(way) => Some((arrow, way.iter().map(|p| canvas.to_screen(*p)).collect())),
        Drawn::Unknown | Drawn::TooLong => None,
    });
    let arrows: Vec<(&Arrow, Vec<Pos2>)> = arrows.collect();
    let aside = aside(&arrows);
    let moved = arrows
        .into_iter()
        .zip(aside)
        .map(|((what, way), aside)| Shaft {
            what,
            way: way.into_iter().map(|p| p + aside).collect(),
            aside,
        });
    moved.collect()
}

/// The line round where the vector could end, or nothing if it is too small to see.
fn edge(canvas: &Canvas<'_>, what: &Arrow, aside: Vec2) -> Vec<Pos2> {
    // Less than that lies under the head of the arrow.
    const LEAST: f32 = 20.0;
    let edge = what.edge.iter().map(|p| canvas.to_screen(*p) + aside);
    let edge: Vec<Pos2> = edge.collect();
    let is_seen = Rect::from_points(&edge).size().max_elem() >= LEAST;
    if is_seen { edge } else { Vec::new() }
}

fn dashes(painter: &Painter, edge: Vec<Pos2>, colour: Color32) {
    let edge = [edge];
    painter.extend(dashed(&edge, Stroke::new(3.5, EDGE), 5.0, 4.0));
    painter.extend(dashed(&edge, Stroke::new(1.5, colour), 5.0, 4.0));
}

/// Those of a frame that has passed.
pub fn passed(canvas: &Canvas<'_>, here: &Here) {
    let look = Look {
        width: 1.5,
        head: 6.0,
        strength: 0.8,
        edge: 0.35,
    };
    for shaft in shafts(canvas, here) {
        arrow(&canvas.painter(), &shaft.way, look, colour(shaft.what.kind));
    }
}

/// Those of the frame on show, with their letters.
pub fn now(canvas: &Canvas<'_>, here: &Here) {
    let painter = canvas.painter();
    let look = match canvas.is_active {
        true => Look {
            width: 3.5,
            head: 13.0,
            strength: 1.0,
            edge: 1.0,
        },
        false => Look {
            width: 2.0,
            head: 9.0,
            strength: 1.0,
            edge: 1.0,
        },
    };
    let shafts = shafts(canvas, here);
    for shaft in &shafts {
        arrow(&painter, &shaft.way, look, colour(shaft.what.kind));
    }
    let mut taken = Vec::new();
    for Shaft { what, way, aside } in &shafts {
        let [from, .., tip] = way[..] else { continue };
        let (kind, ahead) = (what.kind, (tip - from).normalized());
        // Where the tip could be is only of interest while the tool is in use.
        let edge = match canvas.is_active {
            true => edge(canvas, what, *aside),
            false => Vec::new(),
        };
        if !canvas.is_in_sight(tip) {
            dashes(&painter, edge, colour(kind));
            continue;
        }
        // The letter keeps clear of that, unless it goes on for ever.
        let beyond = edge.iter().map(|p| (*p - tip).dot(ahead));
        let at = tip + ahead * (14.0 + beyond.fold(0.0, f32::max).min(60.0));
        dashes(&painter, edge, colour(kind));
        taken.push(letter(&painter, at, kind.letter(), colour(kind), &taken));
    }
    // Of these there is nothing else to show.
    for what in here.arrows.iter().filter(|a| a.drawn == Drawn::Unknown) {
        let (kind, text) = (what.kind, format!("{} ?", what.kind.letter()));
        dashes(&painter, edge(canvas, what, Vec2::ZERO), colour(kind));
        let tail = canvas.to_screen(here.tail);
        if !canvas.is_in_sight(tail) {
            continue;
        }
        let at = tail + vec2(0.0, 24.0);
        taken.push(letter(&painter, at, &text, colour(kind), &taken));
    }
}
