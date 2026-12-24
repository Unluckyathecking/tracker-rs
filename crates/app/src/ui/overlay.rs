//! What is drawn on top of the video: the known length, the points and the axes.

use super::lens::Lens;
use super::looks;
use super::screen::Screen;
use super::theme::palette;
use super::to_check::sign;
use super::view::View;
use super::widgets::handle;
use crate::model::{Aim, End, Session, Step, Tool};
use eframe::egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;

pub fn show(ui: &Ui, session: &mut Session, screen: &mut Screen, view: View) {
    line(ui, session, screen, view);
    points(ui, session, screen, view);
    if session.step() == Step::Graph {
        axes(ui, session, screen, view);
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

/// A circle of the same kind, by its middle and radius.
pub fn ring(painter: &Painter, (middle, radius): (Pos2, f32), width: f32, colour: Color32) {
    let edge = Stroke::new(width + 2.0, Color32::from_black_alpha(170));
    painter.circle_stroke(middle, radius, edge);
    painter.circle_stroke(middle, radius, Stroke::new(width, colour));
}

/// A fainter circle, for what else it may be.
pub fn dashed(painter: &Painter, (middle, radius): (Pos2, f32), colour: Color32) {
    const CORNERS: usize = 72;
    let corner = |n: usize| {
        let angle = n as f32 / CORNERS as f32 * std::f32::consts::TAU;
        middle + radius * Vec2::angled(angle)
    };
    let edge: Vec<Pos2> = (0..=CORNERS).map(corner).collect();
    for (width, colour) in [(3.5, Color32::from_black_alpha(170)), (1.5, colour)] {
        let line = Stroke::new(width, colour);
        painter.extend(Shape::dashed_line(&edge, line, 5.0, 5.0));
    }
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

fn line(ui: &Ui, session: &mut Session, screen: &mut Screen, view: View) {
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
        ends(ui, session, screen, view);
    }
}

fn known_length(session: &Session) -> String {
    let calibration = &session.project().calibration;
    match calibration.scale {
        Some(Scale::Line { length, .. }) => format!("{length} {}", calibration.unit),
        _ => String::new(),
    }
}

fn ends(ui: &Ui, session: &mut Session, screen: &mut Screen, view: View) {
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
        screen.is_held |= handle.is_held();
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
    let (edge, strength) = if marking { (70, 0.5) } else { (200, 1.0) };
    let edge = Color32::from_white_alpha(edge);
    for (object, marks) in session.marks() {
        let fill = looks::colour(ui, object.look).gamma_multiply(strength);
        let to_check = session.project().to_check(object.place);
        for (frame, mark) in marks {
            let at = view.to_screen(mark.pixel);
            if to_check.binary_search(frame).is_ok() {
                sign(&painter, at, 6.0, Stroke::new(4.0, edge));
                sign(&painter, at, 6.0, Stroke::new(2.0, fill));
                continue;
            }
            looks::paint(&painter, object.look, at, 3.4, edge);
            looks::paint(&painter, object.look, at, 2.4, fill);
        }
    }
    let marks = &session.object().marks;
    let Some(mark) = screen.shown().and_then(|frame| marks.get(&frame)) else {
        return;
    };
    let at = view.to_screen(mark.pixel);
    let radius = (mark.radius as f32 * view.scale).max(6.0);
    painter.circle_stroke(at, radius, Stroke::new(4.0, Color32::from_black_alpha(170)));
    painter.circle_stroke(at, radius, Stroke::new(2.0, p.now));
    crosshair(&painter, at, 5.0);
}

pub fn crosshair(painter: &Painter, at: Pos2, reach: f32) {
    let across = [at - vec2(reach, 0.0), at + vec2(reach, 0.0)];
    let down = [at - vec2(0.0, reach), at + vec2(0.0, reach)];
    outlined(painter, across, 1.0, Color32::WHITE);
    outlined(painter, down, 1.0, Color32::WHITE);
}

/// Length of the arrows, in points.
const ARROW: f32 = 58.0;

fn axes(ui: &Ui, session: &mut Session, screen: &mut Screen, view: View) {
    let project = session.project();
    let origin = view.to_screen(project.zero().place);
    let angle = project.calibration.angle as f32;
    // Angles go anticlockwise and the screen's y goes down.
    let along = vec2(angle.cos(), -angle.sin());
    let up = vec2(-angle.sin(), -angle.cos());
    let painter = ui.painter().with_clip_rect(view.rect.expand(14.0));
    for (way, name) in [(along, "x"), (up, "y")] {
        arrow(&painter, origin, way * ARROW);
        let at = origin + way * (ARROW + 13.0);
        painter.circle_filled(at, 9.0, Color32::from_black_alpha(170));
        let font = FontId::proportional(14.0);
        painter.text(at, Align2::CENTER_CENTER, name, font, Color32::WHITE);
    }
    // Moving them would get in the way of a click that means something else.
    if session.is_settled() && session.aim() == Aim::Nothing {
        turn(ui, session, screen, origin, along);
        zero(ui, session, screen, view, origin);
    }
}

fn arrow(painter: &Painter, from: Pos2, reach: Vec2) {
    let tip = from + reach;
    outlined(painter, [from, tip], 1.5, Color32::WHITE);
    for side in [2.6_f32, -2.6] {
        let barb = Vec2::angled(reach.angle() + side) * 9.0;
        outlined(painter, [tip, tip + barb], 1.5, Color32::WHITE);
    }
}

fn zero(ui: &Ui, session: &mut Session, screen: &mut Screen, view: View, at: Pos2) {
    let name = "Zero point";
    let handle = handle(ui, at, name, view.scale);
    handle.paint(ui, at, palette(ui).accent);
    screen.is_held |= handle.is_held();
    if let Some(by) = handle.moved {
        session.move_zero(view.to_video(at + by));
    }
    if handle.is_let_go() {
        session.settle();
    }
    handle
        .response
        .on_hover_text("Zero. Drag it to measure from somewhere else.");
}

fn turn(ui: &Ui, session: &mut Session, screen: &mut Screen, origin: Pos2, along: Vec2) {
    let at = origin + along * ARROW;
    let name = "Direction of the axes";
    let handle = handle(ui, at, name, 1.0);
    screen.is_held |= handle.is_held();
    if handle.is_lit() {
        handle.paint(ui, at, palette(ui).accent);
    }
    if let Some(by) = handle.moved {
        let to = if handle.by_pointer {
            let pointer = handle.response.interact_pointer_pos();
            snap(pointer.unwrap_or(at) - origin)
        } else {
            at + by - origin
        };
        if to.length() > 1.0 {
            session.turn_axes(f64::from(-to.y).atan2(f64::from(to.x)));
        }
    }
    if handle.is_let_go() {
        session.settle();
    }
    handle
        .response
        .on_hover_text("Drag to tilt the axes, for a slope or a tilted camera.");
}

/// Level and upright are what is meant when the arrow is nearly there.
fn snap(to: Vec2) -> Vec2 {
    let near = 0.04 * to.length();
    vec2(
        if to.x.abs() < near { 0.0 } else { to.x },
        if to.y.abs() < near { 0.0 } else { to.y },
    )
}

/// What is looked at enlarged.
#[derive(Clone, Copy)]
pub enum Closer {
    Place,
    /// A circle of this radius, while it is being drawn.
    Drawn(f64),
    /// A circle to say yes to. However small it is, it fills much of the loupe.
    Offered(f64),
}

/// An enlarged look at the place aimed at, or at a circle there, off to one side of it.
pub fn loupe(ui: &Ui, screen: &Screen, view: View, target: Point, what: Closer) -> Option<Lens> {
    const ENLARGE: f32 = 5.0;
    /// Fewer pixels than this across would only be squares.
    const COARSEST: f32 = 10.0;
    let (texture, covers) = screen.picture()?;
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
    let usual = size / (view.scale * ENLARGE).max(3.0);
    // With some of what is around the circle.
    let (across, radius) = match what {
        Closer::Place => (usual, None),
        Closer::Drawn(radius) => (usual.max(4.0 * radius as f32), Some(radius)),
        Closer::Offered(radius) => (COARSEST.max(3.0 * radius as f32), Some(radius)),
    };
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
    if let Some(radius) = radius {
        let radius = radius as f32 * size / across;
        ring(painter, (rect.center(), radius), 2.0, palette(ui).now);
    } else {
        crosshair(painter, rect.center(), 10.0);
    }
    let scale = size / across;
    Some(Lens {
        rect,
        middle: target,
        scale,
    })
}
