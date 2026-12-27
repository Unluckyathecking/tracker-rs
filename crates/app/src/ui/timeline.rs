//! The tape under the video: a dot for each point, like the strip that a ticker
//! timer punches, and the controls to move along it.

use super::given::{self, Told};
use super::looks;
use super::screen::Screen;
use super::signs::Sign;
use super::speed;
use super::theme::{is_short, palette};
use super::times;
use super::trim;
use super::widgets::{arrows, keep_arrows, sign_button};
use crate::model::{Session, Step};
use eframe::egui::{
    Align, Color32, CursorIcon, Frame, Id, Label, Layout, Margin, Painter, Panel, Rect, RichText,
    Sense, Stroke, StrokeKind, TextStyle, Ui, WidgetInfo, pos2, vec2,
};

/// With less than this, the tape is hard to drag along.
const LEAST_TAPE: f32 = 150.0;

/// Room for the clock while a speed can be chosen. It gets longer with some of them, and
/// that must not take the buttons away.
const CLOCK: f32 = 80.0;

/// Where the frames are along the tape.
#[derive(Clone, Copy)]
pub struct Strip {
    left: f32,
    width: f32,
    last: usize,
}

impl Strip {
    pub fn x(self, frame: usize) -> f32 {
        self.left + self.width * frame as f32 / self.last.max(1) as f32
    }

    /// The frame nearest to a place.
    pub fn frame(self, x: f32) -> usize {
        let part = (x - self.left) / self.width.max(1.0);
        (part.clamp(0.0, 1.0) * self.last as f32).round() as usize
    }
}

pub fn show(ui: &mut Ui, session: &mut Session, screen: &mut Screen) {
    let frame = Frame::new()
        .fill(palette(ui).panel)
        .inner_margin(Margin::symmetric(12, if is_short(ui) { 2 } else { 6 }));
    Panel::bottom("timeline")
        .frame(frame)
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                buttons(ui, session);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let has_room = given(ui, session, screen);
                    clock(ui, session, screen);
                    if has_room {
                        trim::button(ui, session);
                    }
                    tape(ui, session, screen);
                });
            });
        });
}

fn buttons(ui: &mut Ui, session: &mut Session) {
    let settled = session.is_settled();
    if sign_button(
        ui,
        settled,
        Sign::Back,
        "Back one frame",
        "Back one frame (left arrow)",
    )
    .clicked()
    {
        session.step_by(-1);
    }
    let playing = session.is_playing();
    let (sign, name) = if playing {
        (Sign::Pause, "Pause")
    } else {
        (Sign::Play, "Play")
    };
    if sign_button(ui, settled, sign, name, &format!("{name} (Space)")).clicked() {
        if playing {
            session.pause();
        } else {
            session.play();
        }
    }
    if sign_button(
        ui,
        settled,
        Sign::On,
        "On one frame",
        "On one frame (right arrow)",
    )
    .clicked()
    {
        session.step_by(1);
    }
}

/// Always the same, or the tape would move under the hand that drags an end, as time
/// zero moves with it.
fn clock_width(ui: &Ui, session: &Session) -> f32 {
    let font = TextStyle::Monospace.resolve(ui.style());
    let longest = session.longest_clock();
    let line = ui
        .painter()
        .layout_no_wrap(longest, font, Color32::PLACEHOLDER);
    line.size().x.ceil()
}

fn clock(ui: &mut Ui, session: &Session, screen: &Screen) {
    let frame = screen.shown().unwrap_or(0);
    let text = RichText::new(session.clock(frame)).monospace();
    // Tables and warnings count from 0 too.
    let hint = format!(
        "Frame {frame}. The first is 0 and the last {}.",
        session.clip.last()
    );
    let width = clock_width(ui, session);
    ui.add_sized(vec2(width, 20.0), Label::new(text).extend())
        .on_hover_text(hint);
}

fn tape(ui: &mut Ui, session: &mut Session, screen: &Screen) {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    let (all, _) = ui.allocate_exact_size(size, Sense::hover());
    let rect = all.shrink2(vec2(trim::ROOM, 0.0));
    let response = ui.interact(rect, Id::unique("tape"), Sense::click_and_drag());
    let enabled = session.is_settled();
    let shown = screen.shown().unwrap_or(0);
    response.widget_info(|| WidgetInfo::slider(enabled, shown as f64, "Frame"));
    let strip = Strip {
        left: rect.left() + 8.0,
        width: rect.width() - 16.0,
        last: session.clip.last(),
    };
    if enabled {
        if let Some(at) = response.interact_pointer_pos() {
            session.pause();
            session.show(strip.frame(at.x));
        }
        if response.has_focus() {
            keep_arrows(ui, response.id);
            if let Some(by) = arrows(ui) {
                session.step_by((by.x - by.y) as isize);
            }
        }
        // The right button has just brought up the frame it was pressed on.
        response.context_menu(|ui| trim::menu(ui, session));
    }
    paint(ui, session, rect, response.has_focus(), strip);
    trim::paint(ui, session, rect, strip);
    trim::handles(ui, session, rect, strip);
    playhead(ui, rect, strip.x(shown));
    response.on_hover_cursor(CursorIcon::PointingHand);
}

fn paint(ui: &Ui, session: &Session, rect: Rect, focused: bool, strip: Strip) {
    let p = palette(ui);
    let data = looks::colour(ui, session.chosen_object().look);
    let painter = ui.painter();
    let edge = if focused {
        Stroke::new(2.0, p.accent)
    } else {
        Stroke::new(1.0, p.line)
    };
    painter.rect(rect, 3.0, p.tape, edge, StrokeKind::Inside);
    let y = rect.center().y;
    let spacing = strip.x(1) - strip.x(0);
    let radius = (0.4 * spacing).clamp(0.8, 2.6);
    let mut before = f32::NEG_INFINITY;
    for (frame, mark) in &session.object().marks {
        let x = strip.x(*frame);
        // On a long clip many points share a place.
        if x - before < 0.5 {
            continue;
        }
        before = x;
        if mark.run.is_none() {
            let square = Rect::from_center_size(pos2(x, y), vec2(1.8, 1.8) * radius);
            painter.rect_filled(square, 0.0, p.fit);
        } else {
            painter.circle_filled(pos2(x, y), radius, data);
        }
    }
    if session.step() == Step::Graph
        && let Some(trouble) = session.trouble()
    {
        trouble_mark(painter, strip.x(trouble.frame), rect, p.fit);
    }
}

fn trouble_mark(painter: &Painter, x: f32, rect: Rect, colour: Color32) {
    let stroke = Stroke::new(1.5, colour);
    painter.vline(x, rect.y_range().shrink(4.0), stroke);
}

fn playhead(ui: &Ui, rect: Rect, x: f32) {
    let now = palette(ui).now;
    let painter = ui.painter();
    let shadow = Stroke::new(5.0, Color32::from_black_alpha(150));
    painter.vline(x, rect.y_range(), shadow);
    painter.vline(x, rect.y_range(), Stroke::new(3.0, now));
    painter.circle(
        pos2(x, rect.top() + 1.0),
        5.0,
        now,
        Stroke::new(1.0, Color32::from_black_alpha(150)),
    );
}

/// The speeds to choose from. Returns whether they are there, and then whether they leave
/// room for the button of the ends. Its menu is also there with the right button on the tape.
fn speeds(ui: &mut Ui, session: &mut Session, screen: &mut Screen) -> Option<bool> {
    let clock = clock_width(ui, session).max(CLOCK);
    let tape = LEAST_TAPE + 2.0 * trim::ROOM;
    let (menu, gap) = (ui.spacing().interact_size.x, ui.spacing().item_spacing.x);
    if speed::beside_tape(ui, session, screen, clock + menu + 3.0 * gap + tape) {
        return Some(true);
    }
    let tight = 4.0;
    ui.spacing_mut().item_spacing.x = tight;
    if speed::beside_tape(ui, session, screen, clock + 2.0 * tight + tape) {
        return Some(false);
    }
    ui.spacing_mut().item_spacing.x = gap;
    None
}

/// The speed of filming and the length, in fewer words where the tape needs the room.
/// Returns whether there is room for the button of the ends.
fn given(ui: &mut Ui, session: &mut Session, screen: &mut Screen) -> bool {
    // The speed is asked for once, before anything rests on it. Pictures have none.
    if session.has_pictures() {
        return times::beside_tape(ui, session, screen, clock_width(ui, session) + LEAST_TAPE);
    }
    if session.step() == Step::Length
        && let Some(has_room) = speeds(ui, session, screen)
    {
        return has_room;
    }
    let (told, length) = (given::speed(session), given::length(session));
    let all: Vec<&Told> = length.iter().chain([&told]).collect();
    let menu = ui.spacing().interact_size.x;
    let tape = LEAST_TAPE + 2.0 * trim::ROOM;
    let rest = clock_width(ui, session) + menu + 2.0 * ui.spacing().item_spacing.x + tape;
    let is_short = given::is_tight(ui, &all, rest);
    if is_short {
        // For the rest of the row too.
        let spacing = ui.spacing_mut();
        spacing.button_padding.x = 4.0;
        spacing.item_spacing.x = 4.0;
        spacing.interact_size.x = 24.0;
    }
    let settled = session.is_settled();
    ui.add_enabled_ui(settled, |ui| {
        speed::button(ui, session, screen, &told, is_short);
    });
    if let Some(length) = &length {
        given::show_length(ui, session, length, is_short);
    }
    true
}
