//! Frequencies: which ones are in the motion of a pendulum, a mass on a spring or a
//! vibrating ruler.

mod graph;
mod model;
mod words;
mod work;

use super::Plugin;
use crate::model::{Answer, Session, Work, tidy_unit};
use crate::ui::theme::{is_short, palette};
use eframe::egui::{
    Color32, ComboBox, EventFilter, Id, Key, Label, Modifiers, Rect, RichText, Role, Sense, Stroke,
    StrokeKind, Ui, WidgetInfo, vec2,
};
use model::{KEY, Settings, Source};
use std::sync::Arc;
use work::{Found, Input};

/// Name of the part that scrolls, for the keyboard.
const LIST: &str = "Frequencies found";

/// What was found, or why nothing could be.
type Told = Result<Arc<Found>, String>;

#[derive(Default)]
pub struct Frequencies {
    /// What the points were when they were last looked at: the state of the project, the
    /// object and the quantity.
    looked: Option<(u64, u32, Source)>,
    /// What to work on, or why that cannot be done.
    input: Option<Result<Arc<Input>, String>>,
    /// What is being worked on.
    asked: Option<Arc<Input>>,
    /// What came of it last. It may be about something else by now.
    known: Option<(Arc<Input>, Told)>,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl Frequencies {
    /// A change of a name, for one, changes no point. Then the answer still holds.
    fn same_or(&self, input: Input) -> Arc<Input> {
        let known = self.known.iter().map(|(of, _)| of);
        let mut had = known.chain(&self.asked);
        had.find(|of| ***of == input)
            .cloned()
            .unwrap_or_else(|| Arc::new(input))
    }

    /// Whether the answer is there, or work on it goes on or can begin.
    fn go_on(&mut self, ui: &Ui, session: &mut Session, source: Source) {
        let now = (session.revision(), session.chosen_object().number, source);
        if self.looked != Some(now) {
            self.looked = Some(now);
            self.input = Some(Input::of(session, source).map(|input| self.same_or(input)));
        }
        let Some(Ok(input)) = &self.input else {
            session.stop_work(KEY);
            return;
        };
        if self
            .known
            .as_ref()
            .is_some_and(|(of, _)| Arc::ptr_eq(of, input))
        {
            session.stop_work(KEY);
            return;
        }
        let is_working = session.is_working(KEY);
        let is_asked = is_working && self.asked.as_ref().is_some_and(|of| Arc::ptr_eq(of, input));
        // Another tool may be saving something, which would be lost. While something is
        // dragged, such as the end of the timeline, the next moment asks for something else.
        let is_held = ui.input(|i| i.pointer.any_down());
        if is_asked || is_held || (session.has_work() && !is_working) {
            return;
        }
        let asked = input.clone();
        self.asked = Some(input.clone());
        session.start_work(Work::new(KEY, move |_, is_wanted| asked.work(is_wanted)));
        // It is passed on in the next frame.
        ui.ctx().request_repaint();
    }

    /// Nothing while it is being worked out.
    fn answer(&self) -> Option<Told> {
        let input = match self.input.as_ref()? {
            Ok(input) => input,
            Err(why) => return Some(Err(why.clone())),
        };
        let (_, found) = self
            .known
            .as_ref()
            .filter(|(of, _)| Arc::ptr_eq(of, input))?;
        Some(found.clone())
    }

    fn choice(&mut self, ui: &mut Ui, session: &mut Session, now: Source) {
        let mut chosen = now;
        ui.horizontal_wrapped(|ui| {
            ui.label("Look in");
            let combo = ComboBox::from_id_salt("quantity for frequencies");
            let combo = combo.selected_text(now.name()).show_ui(ui, |ui| {
                for source in Source::ALL {
                    ui.selectable_value(&mut chosen, source, source.name());
                }
            });
            combo.response.accessible_name("Find the frequencies of");
        });
        if chosen != now {
            self.problem = Settings::choose(session, chosen).err();
        }
    }

    fn range(&mut self, ui: &mut Ui, session: &mut Session, found: &Found, is_whole: bool) {
        let fastest = found.limits.fastest;
        if graph::end(found, false) >= fastest {
            return;
        }
        let mut whole = is_whole;
        let face = format!("Show all up to {}", words::hertz(fastest));
        if ui.checkbox(&mut whole, face).changed() {
            self.problem = Settings::show_whole(session, whole).err();
        }
    }

    fn show(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Some(why) = &self.problem {
            warn(ui, why);
        }
        let settings = Settings::of(session).unwrap_or_default();
        let source = settings.source(session);
        self.choice(ui, session, source);
        scroll_with_keys(ui);
        self.go_on(ui, session, source);
        let found = match self.answer() {
            Some(Ok(found)) => found,
            Some(Err(why)) => {
                ui.label(why);
                return;
            }
            None => {
                let is_ours = session.is_working(KEY) || !session.has_work();
                ui.label(if is_ours {
                    words::LOOKING
                } else {
                    words::WAITS
                });
                return;
            }
        };
        let unit = tidy_unit(&source.quantity().unit(&session.analysis().unit));
        let doubts = words::doubts(session, source, &found);
        let draw = |tool: &mut Self, ui: &mut Ui, session: &mut Session, height: f32| {
            graph::show(ui, &found, &unit, settings.is_whole, height);
            tool.range(ui, session, &found, settings.is_whole);
            ui.add_space(4.0);
        };
        // In a short window the first number has to be in sight.
        let is_low = is_short(ui);
        if !is_low {
            draw(self, ui, session, 200.0);
        }
        if found.waves.is_empty() {
            ui.label("No frequency stands out from the noise.");
        }
        list(ui, &found, 0..1, &unit);
        for doubt in &doubts {
            warn(ui, doubt);
        }
        if is_low {
            draw(self, ui, session, 130.0);
        }
        list(ui, &found, 1..found.waves.len(), &unit);
        let ink = palette(ui).ink;
        ui.label(RichText::new(words::NOTES).strong());
        for note in words::notes(session, source, &found) {
            small(ui, &note, ink);
            ui.add_space(2.0);
        }
        let weak = palette(ui).weak;
        for text in [
            words::about_strength(&found.limits),
            words::about_uncertainty(session, &found),
        ] {
            small(ui, &text, weak);
            ui.add_space(2.0);
        }
    }
}

/// Everything in the panel can be reached by scrolling, so the keys have to do that too.
fn scroll_with_keys(ui: &mut Ui) {
    const LINE: f32 = 40.0;
    let seen = ui.clip_rect();
    let id = Id::unique(LIST);
    let list = ui.interact(seen, id, Sense::focusable_noninteractive());
    list.widget_info(|| WidgetInfo::labeled(Role::ScrollView, true, LIST));
    if !list.has_focus() {
        return;
    }
    let filter = EventFilter {
        vertical_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
    let page = (seen.height() - LINE).max(LINE);
    let keys = [
        (Key::ArrowDown, -LINE),
        (Key::ArrowUp, LINE),
        (Key::PageDown, -page),
        (Key::PageUp, page),
        (Key::End, -1e6),
        (Key::Home, 1e6),
    ];
    let count = |key| ui.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, key)) as f32;
    let by: f32 = keys.into_iter().map(|(key, by)| by * count(key)).sum();
    if by != 0.0 {
        ui.scroll_with_delta(vec2(0.0, by));
    }
}

/// Which part the keyboard has, over everything in it.
fn ring(ui: &Ui, seen: Rect) {
    if ui.memory(|memory| memory.has_focus(Id::unique(LIST))) {
        let stroke = Stroke::new(2.0, palette(ui).accent);
        ui.painter()
            .rect_stroke(seen.shrink(1.0), 3.0, stroke, StrokeKind::Inside);
    }
}

fn small(ui: &mut Ui, text: &str, ink: Color32) {
    ui.add(Label::new(RichText::new(text).size(13.0).color(ink)).wrap());
}

fn warn(ui: &mut Ui, text: &str) {
    small(ui, text, palette(ui).on_alert);
}

fn list(ui: &mut Ui, found: &Found, places: std::ops::Range<usize>, unit: &str) {
    for place in places {
        let Some(wave) = found.waves.get(place) else {
            return;
        };
        let size = if place == 0 { 18.0 } else { 16.0 };
        let told = words::frequency(place, wave);
        ui.label(RichText::new(told).size(size).strong());
        for line in words::about(wave, unit) {
            ui.label(line);
        }
        for warning in words::warnings(wave) {
            warn(ui, &warning);
        }
        ui.add_space(6.0);
    }
}

impl Plugin for Frequencies {
    fn key(&self) -> &'static str {
        KEY
    }

    fn name(&self) -> &'static str {
        "Frequencies"
    }

    fn about(&self) -> &'static str {
        "Find the frequencies in a swing or a vibration, with the period of each."
    }

    fn search(&self) -> &'static str {
        // Not "ruler", "spring", "pendulum" or "oscillation", which Enter takes to other tools.
        "frequency spectrum fourier fft hertz hz period vibrating resonance wave harmonic"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        model::why_not(session)
    }

    fn leave(&mut self, session: &mut Session) {
        session.stop_work(KEY);
        self.problem = None;
        self.asked = None;
    }

    fn hint(&self, _session: &Session) -> String {
        "To use only a part of the clip, drag the ends of the timeline.".into()
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let seen = ui.clip_rect();
        self.show(ui, session);
        ring(ui, seen);
    }

    fn hear(&mut self, _session: &mut Session, answer: Result<Answer, String>) {
        let Some(asked) = self.asked.take() else {
            return;
        };
        let found = answer.and_then(|answer| {
            let found = answer.downcast_ref::<Found>().cloned().map(Arc::new);
            found.ok_or_else(|| "The frequencies could not be worked out.".into())
        });
        self.known = Some((asked, found));
    }
}

#[cfg(test)]
mod tests;
