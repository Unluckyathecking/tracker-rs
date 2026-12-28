//! Saying when numbered pictures were taken. Nothing in them tells, and no time, speed or
//! curve is shown until somebody has.

use super::given::number;
use super::prompt::select_all;
use super::remarks::say;
use super::screen::Screen;
use super::theme::palette;
use super::widgets::main_button;
use crate::model::Session;
use eframe::egui::{
    Button, Context, Id, Key, RichText, Stroke, TextEdit, TextWrapMode, Ui, accesskit::Live,
};
use tracker_core::notation::{typed, written};

const WHY: &str = "Pictures do not say when they were taken. Type what you know, for example from the camera, the flash or the simulation. Every time and speed comes from it.";
const NOT_A_NUMBER: &str =
    "This is not a number that can be used, so nothing was set. Type one above 0, such as 0.05.";
const TWO_MEANINGS: &str = "A comma before three digits can mean two things, so nothing was set. Use a point for the decimals, as in 0.125.";
const ASKS: &str = "Set the times…";

/// What is typed, until it is taken.
#[derive(Clone)]
struct Typed {
    /// The seconds between two pictures, and how many there were in a second. One gives
    /// the other.
    texts: [String; 2],
    /// Which of them was typed in last.
    last: usize,
    is_changed: bool,
    refused: Option<String>,
    /// Which of them is to get the keyboard.
    wants_keyboard: Option<usize>,
}

impl Typed {
    fn new(session: &Session) -> Self {
        let rate = session.project().filmed_at;
        Self {
            texts: rate.map_or_else(Default::default, |rate| {
                [shortened(1.0 / rate), shortened(rate)]
            }),
            last: 0,
            is_changed: false,
            refused: None,
            wants_keyboard: Some(0),
        }
    }

    /// Pictures a second.
    fn rate(&self) -> Result<f64, String> {
        let value = value(&self.texts[self.last])?;
        let rate = if self.last == 0 { 1.0 / value } else { value };
        // What a project can hold.
        let is_possible = (1e-9..=1e18).contains(&rate);
        is_possible
            .then_some(rate)
            .ok_or_else(|| written(NOT_A_NUMBER))
    }
}

/// To six digits, for something that was worked out.
fn shortened(value: f64) -> String {
    number(format!("{value:.5e}").parse().unwrap_or(value))
}

/// A decimal comma does as well as a point, but "1,000" may be a thousand. "0,050" can only
/// be less than one.
fn value(text: &str) -> Result<f64, String> {
    let text = &*typed(text.trim())?;
    if let Some((whole, after)) = text.split_once(',') {
        let is_group = after.len() == 3 && after.bytes().all(|b| b.is_ascii_digit());
        if is_group && !matches!(whole, "" | "0") {
            return Err(TWO_MEANINGS.into());
        }
    }
    let value: f64 = text
        .replace(',', ".")
        .parse()
        .map_err(|_| written(NOT_A_NUMBER))?;
    let is_sensible = value.is_finite() && value > 0.0;
    is_sensible
        .then_some(value)
        .ok_or_else(|| written(NOT_A_NUMBER))
}

fn id() -> Id {
    Id::unique("when the pictures were taken")
}

/// Start afresh the next time.
pub fn forget(ctx: &Context) {
    ctx.data_mut(|data| data.remove::<Typed>(id()));
}

/// The question. Returns whether it is done.
pub fn ask(ui: &mut Ui, session: &mut Session) -> bool {
    let typed: Option<Typed> = ui.data(|data| data.get_temp(id()));
    let mut typed = typed.unwrap_or_else(|| Typed::new(session));
    ui.heading("When were the pictures taken?");
    ui.label(WHY);
    ui.add_space(4.0);
    let [between, rate] = asked(session);
    let mut is_entered = field(ui, &mut typed, 0, &between, "seconds");
    is_entered |= field(ui, &mut typed, 1, &rate, "");
    if let Some(why) = &typed.refused {
        let said = say(ui, why, true);
        ui.ctx()
            .accesskit_node_builder(said.id, |node| node.set_live(Live::Assertive));
    }
    ui.add_space(8.0);
    let (is_set, is_cancelled) = ui
        .horizontal(|ui| {
            let set = main_button(ui, "Set");
            (set.clicked(), ui.button("Cancel").clicked())
        })
        .inner;
    let mut is_done = is_cancelled;
    if is_set || is_entered {
        // What was only looked at stays as exact as it was.
        let is_kept = !typed.is_changed && session.project().filmed_at.is_some();
        match typed.rate() {
            _ if is_kept => is_done = true,
            Ok(rate) => {
                session.set_filmed_at(Some(rate));
                session.settle();
                is_done = true;
            }
            Err(why) => {
                typed.refused = Some(why);
                typed.wants_keyboard = Some(typed.last);
            }
        }
    }
    ui.data_mut(|data| data.insert_temp(id(), typed));
    is_done
}

/// What to type into each box. If only every second picture is there, as others were left
/// out, the time is that between two that are.
fn asked(session: &Session) -> [String; 2] {
    let numbers = session.project().pictures.as_ref();
    match numbers.map(|numbers| (numbers.first(), numbers.step())) {
        Some((first, step)) if step > 1 => [
            format!(
                "Time from picture {first} to {}",
                first.saturating_add(step)
            ),
            format!("or steps of {step} pictures per second"),
        ],
        _ => [
            "Time between two pictures".into(),
            "or pictures per second".into(),
        ],
    }
}

/// One of the two boxes. The other then says the same in its own way. Returns whether Enter
/// was pressed in it.
fn field(ui: &mut Ui, typed: &mut Typed, place: usize, name: &str, unit: &str) -> bool {
    let row = ui.horizontal(|ui| {
        let label = ui.label(name);
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0, palette(ui).line);
        let text = TextEdit::singleline(&mut typed.texts[place]).desired_width(90.0);
        let field = ui.add(text).labelled_by(label.id);
        ui.label(unit);
        field
    });
    let field = row.inner;
    if typed
        .wants_keyboard
        .take_if(|wants| *wants == place)
        .is_some()
    {
        field.request_focus();
        select_all(ui, field.id, &typed.texts[place]);
    }
    if field.changed() {
        typed.last = place;
        typed.is_changed = true;
        typed.refused = None;
        let other = value(&typed.texts[place]).map(|value| shortened(1.0 / value));
        typed.texts[1 - place] = other.unwrap_or_default();
    }
    field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

/// What was said, or the question, beside the tape. Returns whether that leaves `rest` and
/// room for one more button.
pub fn beside_tape(ui: &mut Ui, session: &Session, screen: &mut Screen, rest: f32) -> bool {
    // One picture has no time.
    if session.clip.last() > 0 {
        let rate = session.project().filmed_at;
        let told = rate.map(|rate| {
            // The one that is easier to read, which is most likely the one that was typed.
            let (every, rate) = (shortened(1.0 / rate), shortened(rate));
            if every.len() <= rate.len() {
                format!("Every {every} s")
            } else {
                format!("{rate}/s")
            }
        });
        let face = RichText::new(told.as_deref().unwrap_or(ASKS)).small();
        let mut button = Button::new(face).wrap_mode(TextWrapMode::Extend);
        if told.is_none() {
            button = button.stroke(Stroke::new(1.5, palette(ui).accent));
        }
        let button = ui.add_enabled(session.is_settled(), button);
        screen.wants_times |= button.on_hover_text(WHY).clicked();
    }
    ui.available_width() > rest + ui.spacing().interact_size.x + 40.0
}

/// Under the words that say why there is no graph, if saying the times is what it needs.
pub fn button(ui: &mut Ui, session: &Session, screen: &mut Screen) {
    let is_needed =
        session.has_pictures() && session.clip.last() > 0 && session.project().filmed_at.is_none();
    if is_needed && main_button(ui, ASKS).clicked() {
        screen.wants_times = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::notation::{Decimal, Notation, Style, within};

    #[test]
    fn a_time_is_one_number_above_nothing() {
        for (text, number) in [
            ("0.05", 0.05),
            (" 0,05 ", 0.05),
            ("0,050", 0.05),
            ("1e-6", 1e-6),
            ("250000", 250_000.0),
        ] {
            assert_eq!(value(text), Ok(number), "{text}");
        }
        assert_eq!(value("1,000"), Err(TWO_MEANINGS.into()));
        for text in ["", "0", "-1", "inf", "NaN", "1/20", "fast"] {
            assert_eq!(value(text), Err(NOT_A_NUMBER.into()), "{text}");
        }
    }

    #[test]
    fn with_the_comma_chosen_it_is_the_point_that_is_asked_about() {
        let notation = Notation {
            style: Style::with(Decimal::Comma),
            ..Notation::default()
        };
        within(notation, || {
            assert_eq!(value("1,000"), Ok(1.0));
            assert_eq!(value("0.050"), Ok(0.05));
            assert!(value("1.000").unwrap_err().contains("1000 or 1,000"));
            assert!(value("fast").unwrap_err().contains("such as 0,05"));
            assert_eq!(shortened(0.05), "0,05");
        });
    }

    #[test]
    fn what_was_worked_out_has_no_long_tail() {
        assert_eq!(shortened(1.0 / 0.05), "20");
        assert_eq!(shortened(1.0 / 30.0), "0.0333333");
        assert_eq!(shortened(1.0 / 0.007), "142.857");
    }
}
