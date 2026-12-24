//! The tape under the video: a dot for each point, like the strip that a ticker
//! timer punches, and the controls to move along it.

use super::given::{self, Told};
use super::screen::Screen;
use super::signs::Sign;
use super::theme::{is_short, palette};
use super::widgets::{arrows, keep_arrows, sign_button};
use crate::model::{Session, Step};
use eframe::egui::{
    Align, Color32, CursorIcon, DragValue, Frame, Key, Label, Layout, Margin, Painter, Panel,
    PopupCloseBehavior, Rect, RichText, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    containers::menu::{MenuButton, MenuConfig},
    pos2, vec2,
};

/// Width of the time beside the tape.
const CLOCK: f32 = 80.0;

/// With less than this, the tape is hard to drag along.
const LEAST_TAPE: f32 = 150.0;

pub fn show(ui: &mut Ui, session: &mut Session, screen: &Screen) {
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
                    given(ui, session);
                    clock(ui, session, screen);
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

fn clock(ui: &mut Ui, session: &Session, screen: &Screen) {
    let frame = screen.shown().unwrap_or(0);
    let text = RichText::new(session.clock(frame)).monospace();
    // Tables and warnings count from 0 too.
    let hint = format!(
        "Frame {frame}. The first is 0 and the last {}.",
        session.clip.last()
    );
    ui.add_sized(vec2(CLOCK, 20.0), Label::new(text))
        .on_hover_text(hint);
}

fn tape(ui: &mut Ui, session: &mut Session, screen: &Screen) {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let enabled = session.is_settled();
    let last = session.clip.last();
    let shown = screen.shown().unwrap_or(0);
    response.widget_info(|| WidgetInfo::slider(enabled, shown as f64, "Frame"));
    let strip = rect.shrink2(vec2(8.0, 2.0));
    if enabled {
        if let Some(at) = response.interact_pointer_pos() {
            let part = (at.x - strip.left()) / strip.width().max(1.0);
            session.pause();
            session.show((part.clamp(0.0, 1.0) * last as f32).round() as usize);
        }
        if response.has_focus() {
            keep_arrows(ui, response.id);
            if let Some(by) = arrows(ui) {
                session.step_by((by.x - by.y) as isize);
            }
        }
    }
    let x = |frame: usize| strip.left() + strip.width() * frame as f32 / last.max(1) as f32;
    let focused = response.has_focus();
    paint(ui, session, rect, focused, x);
    playhead(ui, rect, x(shown));
    response.on_hover_cursor(CursorIcon::PointingHand);
}

fn paint(ui: &Ui, session: &Session, rect: Rect, focused: bool, x: impl Fn(usize) -> f32) {
    let p = palette(ui);
    let painter = ui.painter();
    let edge = if focused {
        Stroke::new(2.0, p.accent)
    } else {
        Stroke::new(1.0, p.line)
    };
    painter.rect(rect, 3.0, p.tape, edge, StrokeKind::Inside);
    let y = rect.center().y;
    let spacing = x(1) - x(0);
    let radius = (0.4 * spacing).clamp(0.8, 2.6);
    let mut before = f32::NEG_INFINITY;
    for (frame, mark) in &session.object().marks {
        let x = x(*frame);
        // On a long clip many points share a place.
        if x - before < 0.5 {
            continue;
        }
        before = x;
        if mark.run.is_none() {
            let square = Rect::from_center_size(pos2(x, y), vec2(1.8, 1.8) * radius);
            painter.rect_filled(square, 0.0, p.fit);
        } else {
            painter.circle_filled(pos2(x, y), radius, p.data);
        }
    }
    if session.step() == Step::Graph
        && let Some(trouble) = session.trouble()
    {
        trouble_mark(painter, x(trouble.frame), rect, p.fit);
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

/// Filming speeds that phones offer.
const SPEEDS: [f64; 4] = [120.0, 240.0, 480.0, 960.0];

/// The speed of filming and the length, in fewer words where the tape needs the room.
fn given(ui: &mut Ui, session: &mut Session) {
    let (speed, length) = (given::speed(session), given::length(session));
    let all: Vec<&Told> = length.iter().chain([&speed]).collect();
    let rest = CLOCK + ui.spacing().item_spacing.x + LEAST_TAPE;
    let is_short = given::is_tight(ui, &all, rest);
    if is_short {
        ui.spacing_mut().button_padding.x = 6.0;
    }
    slow_motion(ui, session, &speed, is_short);
    if let Some(length) = &length {
        given::show_length(ui, session, length, is_short);
    }
}

fn slow_motion(ui: &mut Ui, session: &mut Session, told: &Told, is_short: bool) {
    let filmed_at = session.project().filmed_at;
    let settled = session.is_settled();
    ui.add_enabled_ui(settled, |ui| {
        // Or a click in the box for another speed would close the list.
        let stay = MenuConfig::new().close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        let menu = MenuButton::from_button(told.button(is_short)).config(stay);
        let (button, _) = menu.ui(ui, |ui| speeds(ui, session, filmed_at));
        told.explain(button, is_short);
    });
}

fn speeds(ui: &mut Ui, session: &mut Session, filmed_at: Option<f64>) {
    ui.set_max_width(250.0);
    let why = "If the clip plays in slow motion, times are too long. Say how many frames a second it was filmed at.";
    // Outside the menu's own layout, which stretches the lines.
    ui.vertical(|ui| ui.label(why));
    ui.spacing_mut().button_padding = vec2(8.0, 4.0);
    let plain = ui.selectable_label(filmed_at.is_none(), "Not slow motion");
    if plain.clicked() {
        session.set_filmed_at(None);
        session.settle();
        ui.close();
    }
    ui.horizontal(|ui| {
        for speed in SPEEDS {
            let chosen = filmed_at == Some(speed);
            if ui.selectable_label(chosen, format!("{speed:.0}")).clicked() {
                session.set_filmed_at(Some(speed));
                session.settle();
                ui.close();
            }
        }
    });
    ui.horizontal(|ui| {
        let edge = Stroke::new(1.0, palette(ui).line);
        ui.visuals_mut().widgets.inactive.bg_stroke = edge;
        let label = ui.label("Other");
        let mut rate = filmed_at.unwrap_or(session.project().clip.rate);
        let field = DragValue::new(&mut rate)
            .range(1.0..=100_000.0)
            // Or only opening this would change a slower clip.
            .clamp_existing_to_range(false)
            .max_decimals(2)
            // The first digits of a speed are another speed.
            .update_while_editing(false)
            .suffix(" a second");
        let field = ui.add(field).labelled_by(label.id);
        // Left in any other way, it may be half typed.
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if field.changed() && (entered || !field.lost_focus()) {
            session.set_filmed_at(Some(rate));
        }
        if field.drag_stopped() || field.lost_focus() {
            session.settle();
        }
        if field.changed() && entered {
            ui.close();
        }
    });
}
