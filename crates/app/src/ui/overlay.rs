//! What is drawn on top of the video: the known length, the points and the axes.

use super::screen::Screen;
use super::theme::palette;
use super::view::View;
use super::widgets::handle;
use super::{axes, grid};
use crate::model::{Aim, End, Session, Step, Tool};
use eframe::egui::{
    Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;

pub fn show(ui: &Ui, session: &mut Session, screen: &Screen, view: View) {
    grid::show(ui, session, view);
    line(ui, session, screen, view);
    points(ui, session, screen, view);
    if session.step() == Step::Graph {
        axes::show(ui, session, view);
    }
    if let Some(cross) = screen.cross {
        crosshair(ui.painter(), view.to_screen(cross), 14.0);
    }
}

/// A line that shows on any picture: dark at the edges and coloured inside.
pub fn outlined(painter: &Painter, ends: [Pos2; 2], width: f32, colour: Color32) {
    painter.line_segment(
        ends,
        Stroke::new(width + 2.0, Color32::from_black_alpha(170)),
    );
    painter.line_segment(ends, Stroke::new(width, colour));
}

/// Text on a dark plate, kept inside the picture.
pub fn plate(painter: &Painter, inside: Rect, at: Pos2, text: &str) {
    let font = FontId::proportional(13.5);
    let text = painter.layout_no_wrap(text.into(), font, Color32::WHITE);
    let room = inside.shrink(2.0);
    let size = text.size() + vec2(12.0, 6.0);
    let min = at - size / 2.0;
    let min = pos2(
        min.x.min(room.right() - size.x).max(room.left()),
        min.y.min(room.bottom() - size.y).max(room.top()),
    );
    painter.rect_filled(
        Rect::from_min_size(min, size),
        4.0,
        Color32::from_black_alpha(190),
    );
    painter.galley(min + vec2(6.0, 3.0), text, Color32::WHITE);
}

fn line(ui: &Ui, session: &mut Session, screen: &Screen, view: View) {
    let Some((a, b)) = session.line() else {
        return;
    };
    let active = session.aim() == Aim::Length;
    let (a, b) = (view.to_screen(a), view.to_screen(b));
    let colour = palette(ui).now;
    let painter = ui.painter().with_clip_rect(view.rect.expand(2.0));
    outlined(&painter, [a, b], if active { 3.0 } else { 1.5 }, colour);
    let across = (b - a).normalized().rot90() * if active { 0.0 } else { 6.0 };
    for end in [a, b] {
        outlined(&painter, [end - across, end + across], 1.5, colour);
    }
    let known = matches!(
        session.project().calibration.scale,
        Some(Scale::Line { .. })
    );
    if known && !session.is_drafting() {
        // Past the upper end, away from the axes and what moves beside the line.
        let (low, high) = if a.y > b.y { (a, b) } else { (b, a) };
        let at = high + (high - low).normalized() * 20.0;
        plate(&painter, view.rect, at, &known_length(session));
    }
    // The end being chosen is under the pointer, and a handle would take the click.
    if active && screen.first_end.is_none() {
        ends(ui, session, view);
    }
}

fn known_length(session: &Session) -> String {
    let calibration = &session.project().calibration;
    match calibration.scale {
        Some(Scale::Line { length, .. }) => format!("{length} {}", calibration.unit),
        _ => String::new(),
    }
}

fn ends(ui: &Ui, session: &mut Session, view: View) {
    for (end, name) in [
        (End::First, "First end of the line"),
        (End::Second, "Second end of the line"),
    ] {
        let Some((a, b)) = session.line() else {
            return;
        };
        let at = view.to_screen(if end == End::First { a } else { b });
        let handle = handle(ui, at, name, view.scale);
        handle.paint(ui, at, palette(ui).now);
        if let Some(by) = handle.moved {
            session.move_end(end, view.to_video(at + by));
        }
        if handle.is_let_go() {
            session.settle();
        }
    }
}

fn points(ui: &Ui, session: &Session, screen: &Screen, view: View) {
    let p = palette(ui);
    let painter = ui.painter().with_clip_rect(view.rect);
    let marking = session.aim() == Aim::Object(Tool::Mark);
    // Fainter while marking, or they would hide what to click.
    let (edge, fill) = if marking {
        (Color32::from_white_alpha(70), p.data.gamma_multiply(0.5))
    } else {
        (Color32::from_white_alpha(200), p.data)
    };
    let marks = &session.object().marks;
    for mark in marks.values() {
        let at = view.to_screen(mark.pixel);
        painter.circle_filled(at, 3.4, edge);
        painter.circle_filled(at, 2.4, fill);
    }
    let Some(mark) = screen.shown().and_then(|frame| marks.get(&frame)) else {
        return;
    };
    let at = view.to_screen(mark.pixel);
    let radius = (mark.radius as f32 * view.scale).max(6.0);
    painter.circle_stroke(at, radius, Stroke::new(4.0, Color32::from_black_alpha(170)));
    painter.circle_stroke(at, radius, Stroke::new(2.0, p.now));
    crosshair(&painter, at, 5.0);
}

fn crosshair(painter: &Painter, at: Pos2, reach: f32) {
    let across = [at - vec2(reach, 0.0), at + vec2(reach, 0.0)];
    let down = [at - vec2(0.0, reach), at + vec2(0.0, reach)];
    outlined(painter, across, 1.0, Color32::WHITE);
    outlined(painter, down, 1.0, Color32::WHITE);
}

/// An enlarged look at the place aimed at, off to one side of it.
pub fn loupe(ui: &Ui, screen: &Screen, view: View, target: Point) {
    const ENLARGE: f32 = 5.0;
    let Some((texture, covers)) = screen.picture() else {
        return;
    };
    let at = view.to_screen(target);
    let room = ui.max_rect().shrink(4.0);
    let size = (0.45 * room.height()).min(116.0);
    let beside = |at: f32, end: f32| {
        if at + 28.0 + size < end {
            at + 28.0
        } else {
            at - 28.0 - size
        }
    };
    let x = beside(at.x, room.right()).max(room.left());
    let y = beside(at.y, room.bottom()).max(room.top());
    let rect = Rect::from_min_size(pos2(x, y), Vec2::splat(size));
    let across = size / (view.scale * ENLARGE).max(3.0);
    let painter = ui.painter();
    painter.rect_filled(rect.expand(2.0), 4.0, Color32::BLACK);
    painter.image(
        texture,
        rect,
        View::around(covers, target, across),
        Color32::WHITE,
    );
    let edge = Stroke::new(2.0, Color32::WHITE);
    painter.rect_stroke(rect.expand(1.0), 4.0, edge, StrokeKind::Outside);
    crosshair(painter, rect.center(), 10.0);
}
