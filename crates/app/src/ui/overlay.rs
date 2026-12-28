//! What is drawn on top of the video: the known length, the points and the axes.

use super::length_line;
use super::lens::Lens;
use super::looks;
use super::screen::Screen;
use super::theme::palette;
use super::to_check::sign;
use super::trail;
use super::view::View;
use super::widgets::handle;
use crate::model::{Aim, Session, Step, Tool};
use eframe::egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use tracker_core::geom::Point;
use tracker_core::trail::Reach;

/// `takes_clicks` says whether a click on the picture means something.
pub fn show(ui: &Ui, session: &mut Session, screen: &mut Screen, view: View, takes_clicks: bool) {
    length_line::show(ui, session, screen, view);
    points(ui, session, screen, view, takes_clicks);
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
    // Fewer dashes would not look like a circle.
    let length = std::f32::consts::TAU * radius;
    let dash = 0.5 * length / (length / 10.0).round().max(5.0);
    for (width, colour) in [(3.5, Color32::from_black_alpha(170)), (1.5, colour)] {
        let line = Stroke::new(width, colour);
        painter.extend(Shape::dashed_line(&edge, line, dash, dash));
    }
}

/// Text on a dark plate, kept inside the picture. Returns where the plate is.
pub fn plate(painter: &Painter, inside: Rect, at: Pos2, text: &str) -> Rect {
    let font = FontId::proportional(13.5);
    let text = painter.layout_no_wrap(text.into(), font, Color32::WHITE);
    let room = inside.shrink(2.0);
    let size = text.size() + vec2(12.0, 6.0);
    let min = at - size / 2.0;
    let min = pos2(
        min.x.min(room.right() - size.x).max(room.left()),
        min.y.min(room.bottom() - size.y).max(room.top()),
    );
    let plate = Rect::from_min_size(min, size);
    painter.rect_filled(plate, 4.0, Color32::from_black_alpha(190));
    painter.galley(min + vec2(6.0, 3.0), text, Color32::WHITE);
    plate
}

fn points(ui: &Ui, session: &Session, screen: &mut Screen, view: View, takes_clicks: bool) {
    let p = palette(ui);
    let painter = ui.painter().with_clip_rect(view.seen);
    let marking = session.aim() == Aim::Object(Tool::Mark);
    // Fainter while marking, or they would hide what to click.
    let (edge, strength) = if marking { (70, 0.5) } else { (200, 1.0) };
    let edge = Color32::from_white_alpha(edge);
    let now = screen.shown().unwrap_or(session.frame());
    for (object, marks) in session.marks() {
        let fill = looks::colour(ui, object.look).gamma_multiply(strength);
        let to_check = session.project().to_check(object.place);
        let left_out = &session.project().objects[object.place].left_out;
        let trail = session.trail(object);
        let frames = trail.reach.frames(marks, now);
        // Whatever was chosen, the place on show has to be seen to be judged.
        let is_to_check = || to_check.binary_search(&now).is_ok();
        let frames = frames.or_else(|| is_to_check().then_some(now..=now));
        if let Some(frames) = frames.clone().filter(|_| trail.is_joined) {
            trail::line(
                &painter,
                session,
                object,
                frames,
                (view, now),
                (fill, takes_clicks),
            );
        }
        for (frame, mark) in frames.into_iter().flat_map(|frames| marks.range(frames)) {
            // Where that place is now, if the camera moved.
            let Some(place) = session.seen_in(mark.pixel, *frame, now) else {
                continue;
            };
            let at = view.to_screen(place);
            // None of these is outside the part used.
            if to_check.binary_search(frame).is_ok() {
                sign(&painter, at, 6.0, Stroke::new(4.0, edge));
                sign(&painter, at, 6.0, Stroke::new(2.0, fill));
                continue;
            }
            let is_used = session.uses(*frame) && !left_out.contains(frame);
            let (outer, inner, middle) = if is_used {
                (edge, fill, 2.4)
            } else {
                // Empty, as it is not on the graph.
                (fill, Color32::WHITE.gamma_multiply(strength), 1.9)
            };
            looks::paint(&painter, object.look, at, 3.4, outer);
            looks::paint(&painter, object.look, at, middle, inner);
        }
    }
    // They would cover what to click.
    if takes_clicks || !session.is_settled() {
        screen.beside.clear();
    } else {
        screen.beside.show(ui, &painter, session, view, now);
    }
    trail::out_of_sight(ui, &painter, session, view, now, takes_clicks);
    let (object, listed) = (session.object(), session.chosen_object());
    let is_hidden = session.trail(listed).reach == Reach::Nothing;
    let is_seen = |frame: &usize| !is_hidden || session.is_to_check(listed, *frame);
    let shown = screen
        .shown()
        .filter(is_seen)
        .and_then(|frame| Some((frame, object.marks.get(&frame)?)));
    let Some((frame, mark)) = shown else {
        return;
    };
    let at = view.to_screen(mark.pixel);
    let strokes = [(4.0, Color32::from_black_alpha(170)), (2.0, p.now)];
    // What is followed, so a rectangle where that is one.
    let corners = object.block(frame).map(|block| {
        block
            .corners(mark.pixel)
            .map(|corner| view.to_screen(corner))
    });
    for (width, colour) in strokes {
        let stroke = Stroke::new(width, colour);
        match corners {
            Some(corners) => painter.add(Shape::closed_line(corners.to_vec(), stroke)),
            None => painter.circle_stroke(at, (mark.radius as f32 * view.scale).max(6.0), stroke),
        };
    }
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
    let frame = screen.shown().unwrap_or(session.frame());
    // A camera that moved may have lost sight of them.
    let Some((zero_at, ways, can_move)) = session.axes_in(frame) else {
        return;
    };
    let origin = view.to_screen(zero_at);
    let [along, up] = ways.map(|way| vec2(way.x as f32, way.y as f32));
    let painter = ui.painter().with_clip_rect(view.seen.expand(14.0));
    for (way, name) in [(along, "x"), (up, "y")] {
        arrow(&painter, origin, way * ARROW);
        let at = origin + way * (ARROW + 13.0);
        painter.circle_filled(at, 9.0, Color32::from_black_alpha(170));
        let font = FontId::proportional(14.0);
        painter.text(at, Align2::CENTER_CENTER, name, font, Color32::WHITE);
    }
    // Moving them would get in the way of a click that means something else.
    if can_move && session.is_settled() && session.aim() == Aim::Nothing {
        turn(ui, session, screen, view, (zero_at, along));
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

fn turn(
    ui: &Ui,
    session: &mut Session,
    screen: &mut Screen,
    view: View,
    (zero, along): (Point, Vec2),
) {
    let origin = view.to_screen(zero);
    let at = origin + along * ARROW;
    let name = "Direction of the axes";
    let handle = handle(ui, at, name, 1.0);
    screen.is_held |= handle.is_held();
    if handle.is_lit() {
        handle.paint(ui, at, palette(ui).accent);
    }
    if let Some(by) = handle.moved {
        let pointer = handle.response.interact_pointer_pos();
        let to = pointer.filter(|_| handle.by_pointer).unwrap_or(at + by) - origin;
        if to.length() > 1.0 {
            // It may be outside the picture.
            let way = Point::new(f64::from(to.x), f64::from(to.y));
            let to = zero + way * (1.0 / f64::from(view.scale));
            session.point_axes_at(to, handle.by_pointer);
        }
    }
    if handle.is_let_go() {
        session.settle();
    }
    handle
        .response
        .on_hover_text("Drag to tilt the axes, for a slope or a tilted camera.");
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
    let usual = if view.is_enlarged() {
        usual.max(COARSEST)
    } else {
        usual
    };
    if matches!(what, Closer::Place) && view.is_enlarged() && size / usual < 1.5 * view.scale {
        // The picture itself shows the place about as large.
        return None;
    }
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
