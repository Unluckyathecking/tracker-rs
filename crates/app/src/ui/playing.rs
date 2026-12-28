//! The clock beside the tape, and the box that it opens: going to a frame or a time, how
//! the clip plays, the step size, and the size of the picture.
//!
//! Nothing here is called a speed. That word belongs to how the clip was filmed, which
//! changes the measured times. How it plays changes nothing but what is seen.

use super::keys::GO;
use super::screen::Screen;
use super::theme::{is_short, palette, tighten};
use super::widgets::whole_number;
use super::zoom::{Wish, rounded};
use crate::model::{Pace, Session};
use eframe::egui::style::StyleModifier;
use eframe::egui::{
    Align2, Button, Color32, DragValue, Key, Label, Popup, PopupCloseBehavior, Response, RichText,
    Role, Stroke, StrokeKind, TextEdit, TextStyle, Ui, WidgetInfo, vec2,
};

const NAME: &str = "Playing, steps and picture size";

/// On each side of the time. Where the other buttons are narrow it needs the room less than
/// the tape does.
fn padding(ui: &Ui) -> f32 {
    if ui.spacing().button_padding.x > 4.0 {
        4.0
    } else {
        1.0
    }
}

/// How many times as fast as the file, on the button and in words.
const PACES: [(f64, &str, &str); 5] = [
    (0.1, "0.1×", "Play a tenth as fast"),
    (0.25, "0.25×", "Play a quarter as fast"),
    (0.5, "0.5×", "Play half as fast"),
    (1.0, "1×", "Play as fast as the file does"),
    (2.0, "2×", "Play twice as fast"),
];

/// What is being done in the box.
#[derive(Default)]
pub struct Playing {
    /// It has been asked for with a key, and the keyboard goes to the first box in it.
    is_wanted: bool,
    /// Until it is there. The box is not on show at once.
    wants_keyboard: bool,
    frame: Typed,
    time: Typed,
}

/// Text in one of the boxes, and why it was refused.
#[derive(Default)]
struct Typed {
    text: String,
    refused: Option<String>,
}

impl Playing {
    pub fn ask(&mut self) {
        self.is_wanted = true;
    }
}

/// Always the same, or the tape would move under the hand that drags an end, as time
/// zero moves with it.
pub fn clock_width(ui: &Ui, session: &Session) -> f32 {
    let font = TextStyle::Monospace.resolve(ui.style());
    let longest = session.longest_clock();
    let line = ui
        .painter()
        .layout_no_wrap(longest, font, Color32::PLACEHOLDER);
    line.size().x.ceil() + 2.0 * padding(ui)
}

/// The time of the frame on show, on a button that opens the box.
pub fn clock(ui: &mut Ui, session: &mut Session, screen: &mut Screen) {
    let frame = screen.shown().unwrap_or(0);
    let size = vec2(clock_width(ui, session), ui.spacing().interact_size.y);
    let enabled = session.is_settled();
    let button = ui
        .scope(|ui| {
            ui.spacing_mut().button_padding.x = 0.0;
            ui.add_enabled(enabled, Button::new("").min_size(size))
        })
        .inner;
    button.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, NAME));
    let text = RichText::new(session.clock(frame)).monospace();
    ui.put(button.rect, Label::new(text).selectable(false).extend());
    if !is_usual(session) {
        let edge = Stroke::new(2.0, palette(ui).accent);
        let painter = ui.painter();
        painter.rect_stroke(button.rect, 4.0, edge, StrokeKind::Inside);
    }
    let popup = Popup::default_response_id(&button);
    if std::mem::take(&mut screen.playing.is_wanted) && enabled {
        Popup::open_id(ui.ctx(), popup);
        screen.playing.wants_keyboard = true;
    }
    let shown = Popup::menu(&button)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        // In a menu nothing has an edge, and a box to type in would look like words.
        .style(StyleModifier::default())
        .show(|ui| contents(ui, session, screen, frame));
    if shown.is_none() && !screen.playing.wants_keyboard {
        // What was typed and not used is forgotten, and a change has come to its end.
        screen.playing = Playing::default();
    }
    let keys = ui.ctx().format_shortcut(&GO);
    button
        .on_hover_text(hint(session, frame, &keys))
        .on_disabled_hover_text(numbers(session, frame));
}

fn is_usual(session: &Session) -> bool {
    session.pace() == Pace::default() && session.step_size() == 1
}

/// Tables and warnings count from 0 too.
fn numbers(session: &Session, frame: usize) -> String {
    let last = session.clip.last();
    format!("Frame {frame}. The first is 0 and the last {last}.")
}

fn hint(session: &Session, frame: usize, keys: &str) -> String {
    let mut all = vec![numbers(session, frame)];
    let pace = session.pace();
    if pace.times != 1.0 {
        all.push(format!(
            "It plays {} times as fast as the file.",
            pace.times
        ));
    }
    if session.is_late() {
        all.push("This computer cannot keep up, so it plays slower than that.".into());
    }
    if pace.is_over_and_over {
        all.push("It plays over and over.".into());
    }
    if session.step_size() > 1 {
        all.push(format!("Each step is {} frames.", session.step_size()));
    }
    all.push(format!(
        "Click to go to a frame, or to change how it plays and steps ({keys})."
    ));
    all.join("\n")
}

fn contents(ui: &mut Ui, session: &mut Session, screen: &mut Screen, frame: usize) {
    ui.spacing_mut().button_padding.x = 6.0;
    if is_short(ui) {
        tighten(ui);
    }
    ui.spacing_mut().item_spacing = vec2(6.0, 5.0);
    ui.set_min_width(330.0);
    go(ui, session, &mut screen.playing, frame);
    ui.separator();
    play(ui, session);
    ui.separator();
    step(ui, session);
    ui.separator();
    size(ui, screen);
}

fn go(ui: &mut Ui, session: &mut Session, playing: &mut Playing, frame: usize) {
    let mut has_gone = false;
    ui.horizontal(|ui| {
        ui.label("Go to frame");
        let hint = frame.to_string();
        let field = TextEdit::singleline(&mut playing.frame.text);
        let field = ui.add(boxed(field, hint).desired_width(48.0));
        let field = field.accessible_name("Frame to go to");
        if playing.wants_keyboard {
            field.request_focus();
            playing.wants_keyboard = !field.has_focus();
        }
        has_gone |= enter(ui, &field, &mut playing.frame, |text| {
            session.go_to_frame(text)
        });
        ui.label("or time");
        let clock = session.clock(frame);
        let (hint, unit) = clock.split_once(' ').unwrap_or((&clock, "s"));
        let hint = hint.to_owned();
        let field = TextEdit::singleline(&mut playing.time.text);
        let field = ui.add(boxed(field, hint).desired_width(64.0));
        let field = field.accessible_name(match unit {
            "s" => "Time to go to, in seconds".to_owned(),
            unit => format!("Time to go to, in {unit}"),
        });
        has_gone |= enter(ui, &field, &mut playing.time, |text| {
            session.go_to_time(text)
        });
        ui.label(unit);
    });
    let refused = [&playing.frame, &playing.time].map(|typed| typed.refused.as_deref());
    let words = refused.into_iter().flatten().next();
    let text = words.unwrap_or("Type it and press Enter.");
    let ink = if words.is_some() {
        palette(ui).on_alert
    } else {
        palette(ui).weak
    };
    ui.label(RichText::new(text).small().color(ink));
    if has_gone {
        ui.close();
    }
}

fn boxed(field: TextEdit<'_>, hint: String) -> TextEdit<'_> {
    field.hint_text(hint).align(Align2::LEFT_CENTER)
}

/// Go there after Enter. Returns whether it did. If not, the box says why and keeps the
/// keyboard.
fn enter(
    ui: &Ui,
    field: &Response,
    typed: &mut Typed,
    go: impl FnOnce(&str) -> Result<(), String>,
) -> bool {
    if field.changed() {
        typed.refused = None;
    }
    let is_enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if !is_enter || typed.text.trim().is_empty() {
        return false;
    }
    typed.refused = go(&typed.text).err();
    if typed.refused.is_some() {
        field.request_focus();
    }
    typed.refused.is_none()
}

fn play(ui: &mut Ui, session: &mut Session) {
    let mut pace = session.pace();
    ui.horizontal(|ui| {
        ui.label("Play");
        ui.spacing_mut().item_spacing.x = 3.0;
        for (times, face, name) in PACES {
            let button = Button::selectable(pace.times == times, face).frame_when_inactive(true);
            if ui.add(button).accessible_name(name).clicked() {
                pace.times = times;
            }
        }
        ui.add_space(6.0);
        ui.checkbox(&mut pace.is_over_and_over, "Over and over")
            .on_hover_text("Begin again at the start of the part you use.");
    });
    session.set_pace(pace);
    let text = if session.is_late() {
        "This computer cannot keep up, so it plays slower. No time on the graph changes."
    } else {
        "Only for looking. No time on the graph changes."
    };
    explain(ui, text);
}

fn explain(ui: &mut Ui, text: &str) {
    let text = RichText::new(text).small().color(palette(ui).weak);
    ui.add(Label::new(text).wrap());
}

fn step(ui: &mut Ui, session: &mut Session) {
    ui.horizontal(|ui| {
        ui.label("Step size");
        let mut frames = session.step_size();
        // A project from elsewhere can have any, and to look at it must not change it.
        let last = session.clip.last().max(1);
        let noun = if frames == 1 { " frame" } else { " frames" };
        let field = DragValue::new(&mut frames)
            .range(1..=last)
            .clamp_existing_to_range(false)
            .speed(0.1)
            .custom_parser(whole_number)
            .update_while_editing(false)
            .suffix(noun);
        let field = ui.add(field).accessible_name("Step size, in frames");
        if field.changed() {
            session.set_step_size(frames);
        }
        if field.drag_stopped() || (field.changed() && !field.dragged()) {
            session.settle();
        }
    });
    let text = if session.step_size() == 1 {
        "How far a step or a marking click goes. Larger steps put fewer points on the graph."
    } else {
        "Only these frames count. Points between them are kept, but are not on the graph."
    };
    explain(ui, text);
}

fn size(ui: &mut Ui, screen: &mut Screen) {
    let times = screen.zoom.times();
    ui.horizontal(|ui| {
        ui.label("Picture");
        let is_whole = screen.zoom.is_whole();
        let mut button = |ui: &mut Ui, face: &str, name: &str, wish: Wish, enabled: bool| {
            let button = Button::new(face).min_size(ui.spacing().interact_size);
            if ui
                .add_enabled(enabled, button)
                .accessible_name(name)
                .clicked()
            {
                screen.zoom.wish(wish);
            }
        };
        button(ui, "−", "Smaller picture", Wish::Smaller, !is_whole);
        button(ui, "+", "Larger picture", Wish::Larger, true);
        button(ui, "Whole", "Whole picture", Wish::Whole, !is_whole);
        ui.label(format!("{}×", rounded(times)));
    });
    explain(
        ui,
        "Or the keys +, − and 0, or the wheel. Move it with the right button or Alt and an arrow key.",
    );
}
