//! Pointing at the object to track it. The circle is on show before anything begins: under
//! a pointer that rests, or in answer to a click that came before it was there.

use super::lens::Lens;
use super::overlay::{self, Closer, crosshair, dashed, ring};
use super::screen::Screen;
use super::shown::Shown;
use super::theme::palette;
use super::video::move_cross;
use super::view::View;
use crate::model::{Aim, Session, Tool};
use eframe::egui::{Context, Key, Modifiers, Popup, Pos2, Response, Ui};
use std::time::Duration;
use tracker_core::follow::Circle;
use tracker_core::geom::Point;
use tracker_core::track::Object;

/// A pointer that moves no further than this is at rest, in points. No hand is quite still.
const STILL: f32 = 4.0;

/// Seconds at rest before the program looks for a circle.
const REST: f64 = 0.05;

/// A yes counts only for what has been on show this long, in seconds. The second half of
/// a double click comes sooner.
pub const SEEN: f64 = 0.4;

/// Nobody draws a circle on purpose in less than this, in seconds.
const DRAWN: f64 = 0.2;

/// A click may slip this far and still be one, in points.
const SLIP: f32 = 6.0;

/// Once a circle is asked for, less than this is none, in points. A small ball needs no
/// more.
const LEAST: f32 = 3.0;

/// Smaller circles are shown enlarged too, in points.
const SMALL: f64 = 20.0;

/// What the pointer is doing on the video.
#[derive(Default)]
pub struct Pointing {
    rest: Option<Rest>,
    press: Option<Press>,
    /// The question on show, by its number.
    question: Option<(u64, Shown)>,
    /// How long the middle of a circle has been on show, while its edge is being chosen.
    middle: Shown,
    /// How long the circle has gone from that middle to the cross, not to the pointer.
    to_cross: Shown,
    /// The enlarged picture of the circle on show.
    lens: Option<Lens>,
    /// The question during which somebody tried to draw in the enlarged picture.
    missed: Option<u64>,
}

/// A place where the pointer rests.
#[derive(Clone, Copy)]
struct Rest {
    frame: usize,
    at: Point,
    since: f64,
    /// How long its circle has been on show.
    circle: Shown,
}

/// The button is down. What it means is settled when it goes down, as something else may
/// come on show before it is let go.
#[derive(Clone, Copy)]
struct Press {
    frame: usize,
    from: Pos2,
    since: f64,
    /// The question it answers.
    question: u64,
    means: Means,
    /// Whether it is in the enlarged picture, where a click means what is seen there.
    in_lens: bool,
    /// Whether the middle of the circle had only just come, so that this cannot be a click
    /// on its edge.
    is_early: bool,
    /// Whether it is drawing a circle.
    draws: bool,
}

impl Press {
    fn is_yes(&self) -> bool {
        matches!(self.means, Means::Yes(_))
    }
}

#[derive(Clone, Copy)]
enum Means {
    /// Yes to the circle on show.
    Yes(Object),
    Place(Point),
}

pub fn is_about(session: &Session) -> bool {
    matches!(
        session.aim(),
        Aim::Object(Tool::Follow) | Aim::Outline | Aim::Circle
    )
}

fn now(ctx: &Context) -> f64 {
    ctx.input(|i| i.time)
}

/// Act on the pointer or the keyboard. Returns the place aimed at, if any.
pub fn point(
    ui: &Ui,
    response: &Response,
    session: &mut Session,
    screen: &mut Screen,
    view: View,
) -> Option<Point> {
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    move_cross(ui, response, session, screen);
    if ui.input(|i| i.pointer.is_moving()) {
        screen.cross = None;
    }
    if session.aim() != Aim::Circle {
        screen.first_end = None;
    }
    let target = screen.cross.or(pointer.map(|p| view.to_video(p)));
    let Some(frame) = frame(session, screen) else {
        screen.pointing = Pointing::default();
        screen.first_end = None;
        session.look_away();
        session.drop_circle();
        return target;
    };
    press(ui, response, session, screen, view, frame);
    let by_pointer = ui.input(|i| i.pointer.any_released());
    if response.clicked()
        && !by_pointer
        && let Some(at) = screen.cross
        && screen.pointing.may_answer(session)
        && (screen.first_end.is_none() || screen.pointing.to_cross.is_seen())
        && (session.aim() != Aim::Outline || session.is_chosen())
    {
        match meant(session, at) {
            Some(object) => session.track(frame, Circle::Found(object)),
            None => act(session, screen, view, frame, at),
        }
    }
    rest(ui, response, session, screen, view, frame);
    draw_on(session, screen, target);
    if session.wants_look() {
        // It begins before the next drawing, and a pointer at rest asks for none.
        ui.ctx().request_repaint();
    }
    target
}

/// The outline on show, if Enter here says yes to it. That needs no aim, unless the cross
/// has gone on to something else.
fn meant(session: &Session, at: Point) -> Option<Object> {
    session.offered().filter(|_| session.asked_at() == Some(at))
}

/// Whether the middle of the circle has only just been chosen.
fn is_early(screen: &Screen) -> bool {
    screen.first_end.is_some() && !screen.pointing.middle.is_seen()
}

/// Whether something is in front that the next click closes, so that it means no more.
pub fn is_covered(ctx: &Context) -> bool {
    Popup::is_any_open(ctx) || ctx.memory(|memory| memory.top_modal_layer().is_some())
}

/// The frame asked for, once its picture is there to point at.
fn frame(session: &Session, screen: &Screen) -> Option<usize> {
    let shown = screen.shown().filter(|_| !screen.is_blank());
    shown.filter(|frame| *frame == session.frame())
}

impl Pointing {
    /// Whether a drag in the enlarged picture has just done nothing.
    pub fn has_missed(&self, session: &Session) -> bool {
        self.missed == Some(session.questions())
    }

    /// Whether nothing is asked, or it has been asked for long enough.
    fn may_answer(&self, session: &Session) -> bool {
        let number = session.questions();
        let settled = |(asked, shown): (u64, Shown)| asked == number && shown.is_seen();
        session.aim() == Aim::Object(Tool::Follow) || self.question.is_some_and(settled)
    }

    fn show_question(&mut self, ctx: &Context, number: u64) {
        let same = self.question.filter(|(asked, _)| *asked == number);
        let mut shown = same.map_or(Shown::default(), |(_, shown)| shown);
        shown.draw(ctx, SEEN);
        self.question = Some((number, shown));
    }

    /// The button goes down here.
    fn begin(
        &self,
        session: &Session,
        view: View,
        frame: usize,
        from: Pos2,
        now: f64,
    ) -> Option<Press> {
        if !self.may_answer(session) {
            return None;
        }
        let rest = self
            .rest
            .filter(|rest| view.to_screen(rest.at).distance(from) <= STILL);
        let is_seen = rest.is_some_and(|rest| rest.circle.is_seen());
        let is_to_judge = session.aim() == Aim::Outline || session.was_lost_at_once();
        let lens = self.lens.filter(|_| is_to_judge);
        let in_lens = lens.and_then(|lens| lens.to_video(from));
        let means = match (session.found_here().filter(|_| is_seen), in_lens) {
            (Some(found), _) => Means::Yes(found),
            (None, Some(at)) => Means::Place(at),
            (None, None) => Means::Place(rest.map_or(view.to_video(from), |rest| rest.at)),
        };
        Some(Press {
            frame,
            from,
            since: now,
            question: session.questions(),
            means,
            in_lens: in_lens.is_some(),
            is_early: false,
            draws: false,
        })
    }
}

/// From the button going down to its being let go: a click, or a drag that draws a circle.
fn press(
    ui: &Ui,
    response: &Response,
    session: &mut Session,
    screen: &mut Screen,
    view: View,
    frame: usize,
) {
    let (now, pointer) = ui.input(|i| (i.time, i.pointer.clone()));
    let Some(at) = pointer.interact_pos() else {
        return;
    };
    let is_here = response.is_pointer_button_down_on() || response.clicked();
    if pointer.primary_pressed() && is_here && !screen.closes {
        let from = pointer.press_origin().unwrap_or(at);
        let is_early = is_early(screen);
        let begun = screen.pointing.begin(session, view, frame, from, now);
        screen.pointing.press = begun.map(|press| Press { is_early, ..press });
    }
    let Some(mut press) = screen.pointing.press.take() else {
        return;
    };
    let was_dropped = press.draws && !session.is_drawing();
    let is_other = press.frame != frame || press.question != session.questions();
    if is_other || was_dropped {
        session.drop_circle();
        return;
    }
    let far = press.from.distance(at);
    if press.in_lens && far >= SLIP {
        // A circle drawn there would be a much smaller one somewhere else.
        screen.pointing.missed = Some(press.question);
        return;
    }
    let is_first = session.aim() == Aim::Circle && screen.first_end.is_none();
    let least = if is_first { LEAST } else { SLIP };
    if far >= least && !press.in_lens {
        press.draws = true;
        screen.first_end = None;
    }
    if press.draws {
        session.draw_circle(view.to_video(press.from), view.to_video(at));
    }
    if pointer.primary_down() {
        screen.pointing.press = Some(press);
    } else if !pointer.primary_released() {
        session.drop_circle();
    } else if !press.draws {
        release(session, screen, view, press, far >= LEAST && !press.in_lens);
    } else if far >= LEAST && now - press.since >= DRAWN {
        session.finish_circle(frame);
    } else {
        // Nobody can have seen what it held.
        session.draw_outline();
    }
}

/// The button is let go where it went down, or nearly so.
fn release(
    session: &mut Session,
    screen: &mut Screen,
    view: View,
    press: Press,
    has_slipped: bool,
) {
    if press.is_early {
        return;
    }
    match press.means {
        // It may be a circle round a small ball, and must not say yes to another.
        _ if has_slipped && (session.aim() == Aim::Outline || press.is_yes()) => {
            session.draw_outline();
        }
        Means::Yes(object) => session.track(press.frame, Circle::Found(object)),
        Means::Place(at) => act(session, screen, view, press.frame, at),
    }
}

/// A click or Enter at this place.
fn act(session: &mut Session, screen: &mut Screen, view: View, frame: usize, at: Point) {
    if session.aim() != Aim::Circle || session.was_lost_at_once() {
        session.click(frame, at);
        return;
    }
    // Two clicks draw it as well as a drag does.
    match screen.first_end {
        Some(middle) if view.to_screen(middle).distance(view.to_screen(at)) >= LEAST => {
            screen.first_end = None;
            session.draw_circle(middle, at);
            session.finish_circle(frame);
        }
        Some(_) => {}
        None => {
            screen.first_end = Some(at);
            session.draw_circle(at, at);
        }
    }
}

/// Between the two clicks, the circle goes with the pointer.
fn draw_on(session: &mut Session, screen: &mut Screen, target: Option<Point>) {
    if screen.first_end.is_some() && !session.is_drawing() {
        // It has been taken back.
        screen.first_end = None;
    }
    if let (Some(middle), Some(edge)) = (screen.first_end, target) {
        session.draw_circle(middle, edge);
    }
}

/// Look for a circle where the pointer rests, and let go of the one it has left.
fn rest(
    ui: &Ui,
    response: &Response,
    session: &mut Session,
    screen: &mut Screen,
    view: View,
    frame: usize,
) {
    let (now, is_down) = (now(ui.ctx()), ui.input(|i| i.pointer.any_down()));
    let is_for_one = session.aim() == Aim::Object(Tool::Follow) && !session.is_playing();
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let pointer = pointer.filter(|_| is_for_one && screen.cross.is_none());
    let is_here = |rest: &Rest| {
        let at = view.to_screen(rest.at);
        rest.frame == frame && pointer.is_some_and(|p| p.distance(at) <= STILL)
    };
    let known = screen.pointing.rest.filter(is_here);
    if known.is_none() {
        session.look_away();
    }
    let new = pointer.filter(|_| !is_down).map(|at| Rest {
        frame,
        at: view.to_video(at),
        since: now,
        circle: Shown::default(),
    });
    screen.pointing.rest = known.or(new);
    let Some(rest) = screen.pointing.rest.filter(|_| !is_down) else {
        return;
    };
    let left = REST - (now - rest.since);
    if left > 0.0 {
        ui.ctx()
            .request_repaint_after(Duration::from_secs_f64(left));
    } else {
        session.look_at(frame, rest.at);
    }
}

/// Whether keys mean the video: nothing else has the keyboard, and no menu is in front.
fn is_keyboard_free(ctx: &Context) -> bool {
    !ctx.egui_wants_keyboard_input() && !Popup::is_any_open(ctx)
}

/// See whether the keyboard is free once everything has been drawn. An Enter that ends the
/// typing in a box has set it free by then, and must not be a yes as well. Nor must the
/// second of two quick ones.
pub fn watch_keyboard(ctx: &Context, screen: &mut Screen, has_no_dialog: bool) {
    if has_no_dialog && is_keyboard_free(ctx) {
        screen.free.draw(ctx, SEEN);
    } else {
        screen.free = Shown::default();
    }
}

/// Wherever the pointer is, as after a tap, Enter says yes to the circle on show. If there
/// are others that it may be, one has to be chosen first. The arrows do that before they
/// mean anything else.
pub fn answer(ctx: &Context, session: &mut Session, screen: &Screen) {
    if session.has_other_outlines() && !ctx.text_edit_focused() {
        let count = |key| ctx.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, key));
        let next = count(Key::ArrowRight) + count(Key::ArrowDown);
        let before = count(Key::ArrowLeft) + count(Key::ArrowUp);
        if next != before {
            session.show_other_outline(next > before);
        }
    }
    let is_free = screen.free.is_seen() && is_keyboard_free(ctx);
    let is_pressed = is_free && ctx.input(|i| i.key_pressed(Key::Enter));
    if is_pressed
        && let (Some(shown), Some(frame)) = (session.offered(), frame(session, screen))
        && session.is_chosen()
        && screen.pointing.may_answer(session)
    {
        session.track(frame, Circle::Found(shown));
    }
}

/// Count how long everything has been on show that a yes can be about. It begins again
/// after another frame, a menu or a dialog. Each count asks for drawings until it is over,
/// so there is none for what is not on show, or the window would never come to rest.
fn count_time(ctx: &Context, session: &Session, screen: &mut Screen) {
    let (is_clear, aim) = (!is_covered(ctx), session.aim());
    let pointing = &mut screen.pointing;
    if is_clear && matches!(aim, Aim::Outline | Aim::Circle) {
        pointing.show_question(ctx, session.questions());
    } else {
        pointing.question = None;
    }
    let has_middle = is_clear && aim == Aim::Circle && screen.first_end.is_some();
    if has_middle {
        pointing.middle.draw(ctx, SEEN);
    } else {
        pointing.middle = Shown::default();
    }
    if has_middle && screen.cross.is_some() {
        pointing.to_cross.draw(ctx, SEEN);
    } else {
        pointing.to_cross = Shown::default();
    }
    if let Some(rest) = &mut pointing.rest {
        if is_clear && session.found_here().is_some() {
            rest.circle.draw(ctx, SEEN);
        } else {
            rest.circle = Shown::default();
        }
    }
}

/// Paint the circles. Returns whether one is so small that it is shown enlarged too.
pub fn paint(
    ui: &Ui,
    session: &Session,
    screen: &mut Screen,
    view: View,
    target: Option<Point>,
) -> bool {
    screen.pointing.lens = None;
    if frame(session, screen).is_none() {
        return false;
    }
    count_time(ui.ctx(), session, screen);
    let lit = match session.aim() {
        Aim::Outline => session.offered().map(round),
        Aim::Circle => session.circle(),
        Aim::Object(Tool::Follow) => session.circle().or_else(|| {
            let found = session.found_here();
            screen.pointing.rest.and(found).map(round)
        }),
        _ => None,
    };
    let painter = ui.painter().with_clip_rect(view.rect);
    let colour = palette(ui).now;
    for (middle, radius) in session.other_outlines().map(round) {
        let circle = (view.to_screen(middle), radius as f32 * view.scale);
        dashed(&painter, circle, colour);
    }
    if let Some((middle, radius)) = lit {
        let circle = (view.to_screen(middle), radius as f32 * view.scale);
        ring(&painter, circle, 3.0, colour);
    }
    if let Some(at) = session.looks_at() {
        crosshair(&painter, view.to_screen(at), 14.0);
    }
    // The place to begin a new circle matters more than the one before.
    let is_old = session.aim() == Aim::Circle
        && !session.is_drawing()
        && !session.was_lost_at_once()
        && target.is_some();
    let small = lit.filter(|(_, radius)| !is_old && radius * f64::from(view.scale) < SMALL);
    if let Some(circle) = small {
        screen.pointing.lens = enlarge(ui, session, screen, view, circle);
    }
    small.is_some()
}

/// Show this circle enlarged, and what is seen there of the others.
fn enlarge(
    ui: &Ui,
    session: &Session,
    screen: &Screen,
    view: View,
    (middle, radius): (Point, f64),
) -> Option<Lens> {
    let what = if session.is_drawing() {
        Closer::Drawn(radius)
    } else {
        Closer::Offered(radius)
    };
    let lens = overlay::loupe(ui, screen, view, middle, what)?;
    let painter = ui.painter().with_clip_rect(lens.rect);
    for (middle, radius) in session.other_outlines().map(round) {
        let circle = (lens.to_screen(middle), radius as f32 * lens.scale);
        dashed(&painter, circle, palette(ui).now);
    }
    Some(lens)
}

fn round(object: Object) -> (Point, f64) {
    (object.centre, object.radius)
}
