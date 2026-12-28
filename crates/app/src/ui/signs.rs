//! Signs on buttons, drawn here because the built-in fonts have none.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Undo,
    Redo,
    Back,
    On,
    Play,
    Pause,
    Menu,
    Tick,
    Plus,
    /// Two square brackets, for the ends of a part.
    Ends,
    /// An arrow down onto a tray.
    Save,
    /// A magnifying glass.
    Zoom,
    /// To what is above, and to what is below.
    Above,
    Below,
}

/// Half the height of a sign, in points.
const HALF: f32 = 6.5;

pub fn paint(painter: &Painter, sign: Sign, at: Pos2, colour: Color32) {
    let line = Stroke::new(1.8, colour);
    let bar = |x: f32| Rect::from_center_size(at + vec2(x, 0.0), vec2(3.2, 2.0 * HALF));
    match sign {
        Sign::Undo => turn(painter, at, -1.0, line),
        Sign::Redo => turn(painter, at, 1.0, line),
        Sign::Play => triangle(painter, at + vec2(1.0, 0.0), HALF, colour),
        Sign::Pause => {
            painter.rect_filled(bar(-3.2), 1.0, colour);
            painter.rect_filled(bar(3.2), 1.0, colour);
        }
        Sign::On => step(painter, at, 1.0, line),
        Sign::Back => step(painter, at, -1.0, line),
        Sign::Menu => {
            for y in [-4.5, 0.0, 4.5] {
                painter.hline(at.x - 7.0..=at.x + 7.0, at.y + y, line);
            }
        }
        Sign::Ends => {
            for side in [-1.0, 1.0] {
                let corners = [(3.5, -5.5), (7.0, -5.5), (7.0, 5.5), (3.5, 5.5)];
                let bracket = corners.map(|(x, y)| at + vec2(side * x, y));
                painter.line(bracket.to_vec(), line);
            }
        }
        Sign::Save => {
            painter.vline(at.x, at.y - 7.0..=at.y + 2.0, line);
            let barbs = [vec2(-3.5, -1.5), vec2(0.0, 2.0), vec2(3.5, -1.5)];
            painter.line(barbs.map(|c| at + c).to_vec(), line);
            let tray = [
                vec2(-6.5, 2.5),
                vec2(-6.5, 6.0),
                vec2(6.5, 6.0),
                vec2(6.5, 2.5),
            ];
            painter.line(tray.map(|c| at + c).to_vec(), line);
        }
        Sign::Zoom => {
            let middle = at + vec2(-1.5, -1.5);
            painter.circle_stroke(middle, 4.6, line);
            let grip = [middle + vec2(3.4, 3.4), at + vec2(6.5, 6.5)];
            painter.line_segment(grip, Stroke::new(2.4, colour));
        }
        Sign::Above | Sign::Below => {
            let side = if sign == Sign::Above { -1.0 } else { 1.0 };
            let corners = [vec2(-5.0, -2.5), vec2(0.0, 2.5), vec2(5.0, -2.5)];
            painter.line(corners.map(|c| at + side * c).to_vec(), line);
        }
        Sign::Tick => {
            let corners = [vec2(-4.5, 0.5), vec2(-1.5, 3.5), vec2(4.5, -3.5)];
            painter.line(corners.map(|c| at + c).to_vec(), line);
        }
        Sign::Plus => {
            painter.hline(at.x - 6.0..=at.x + 6.0, at.y, line);
            painter.vline(at.x, at.y - 6.0..=at.y + 6.0, line);
        }
    }
}

/// An arrow bent over the top, pointing down at one side.
fn turn(painter: &Painter, at: Pos2, side: f32, line: Stroke) {
    let point = |angle: f32| at + vec2(side * angle.cos(), -angle.sin()) * 6.0 + vec2(0.0, 2.0);
    let arc = (0..=14).map(|i| point(PI * (i as f32 / 14.0))).collect();
    painter.line(arc, line);
    let tip = point(0.0) + vec2(0.0, 1.5);
    let barb = |x: f32| [tip, tip + vec2(x, -4.5)];
    painter.line_segment(barb(4.0), line);
    painter.line_segment(barb(-4.0), line);
}

/// A chevron against a bar.
fn step(painter: &Painter, at: Pos2, side: f32, line: Stroke) {
    let place = |x: f32, y: f32| pos2(at.x + side * x, at.y + y);
    painter.line(
        vec![place(-4.0, -5.0), place(1.5, 0.0), place(-4.0, 5.0)],
        line,
    );
    painter.line_segment([place(4.5, -5.0), place(4.5, 5.0)], line);
}

fn triangle(painter: &Painter, at: Pos2, half: f32, colour: Color32) {
    let corners = vec![
        at + vec2(-0.8 * half, -half),
        at + vec2(half, 0.0),
        at + vec2(-0.8 * half, half),
    ];
    painter.add(Shape::convex_polygon(corners, colour, Stroke::NONE));
}

pub const TICK_ROOM: Vec2 = vec2(13.0, 20.0);
