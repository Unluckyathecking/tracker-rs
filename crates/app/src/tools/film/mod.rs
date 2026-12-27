//! Saves the clip, or the part in use, as a video with the track drawn on it.

mod model;
mod save;

use super::{Canvas, Plugin};
use crate::model::{Answer, Session, Work};
use crate::ui::theme::palette;
use eframe::egui::{Button, ProgressBar, RichText, Ui};
use model::{Choices, KEY};
use save::Target;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;
use tracker_core::film::Film;
use tracker_core::geom::Point;

/// How often to look how far it is.
const LOOK: Duration = Duration::from_millis(100);
/// Seconds that the outcome stays on the video if the tool is not in use.
const STAYS: f64 = 8.0;

#[derive(Default)]
pub struct SaveFilm {
    choices: Choices,
    state: State,
    /// What came of the last one.
    outcome: Option<Outcome>,
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    /// The button has been pressed. The colours are only known where the video is drawn.
    Pressed,
    /// The dialog is open.
    Asking {
        film: Arc<Film>,
        answer: Receiver<Option<PathBuf>>,
    },
    Saving(Saving),
}

struct Saving {
    name: String,
    /// Pictures drawn so far, and how many there are.
    drawn: Arc<AtomicUsize>,
    all: usize,
}

struct Outcome {
    /// What happened, in one sentence.
    said: String,
    notes: Vec<String>,
    is_bad: bool,
    /// When it was first shown on the video, in seconds of the window.
    since: Option<f64>,
    /// The panel has shown it, so the video need not.
    is_seen: bool,
}

impl Outcome {
    fn good(said: String, notes: Vec<String>) -> Self {
        Self {
            said,
            notes,
            is_bad: false,
            since: None,
            is_seen: false,
        }
    }

    fn bad(said: impl Into<String>) -> Self {
        Self {
            is_bad: true,
            ..Self::good(said.into(), Vec::new())
        }
    }
}

impl Saving {
    fn part(&self) -> f32 {
        self.drawn.load(Ordering::Relaxed) as f32 / self.all.max(1) as f32
    }
}

impl SaveFilm {
    /// Go on as far as can be without waiting.
    fn go_on(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let ctx = canvas.painter().ctx().clone();
        if matches!(self.state, State::Pressed) {
            let rgb = |colour: eframe::egui::Color32| [colour.r(), colour.g(), colour.b()];
            let film = model::film(
                session,
                self.choices,
                |look| rgb(canvas.colour_of(look)),
                rgb(canvas.colour()),
            );
            self.state = State::Asking {
                film: Arc::new(film),
                answer: save::ask(&model::file_name(session), &ctx),
            };
        }
        if let State::Asking { film, answer } = &self.state {
            match answer.try_recv() {
                Err(TryRecvError::Empty) => ctx.request_repaint_after(LOOK),
                Ok(Some(path)) => {
                    let film = film.clone();
                    self.start(session, film, path);
                }
                Ok(None) | Err(TryRecvError::Disconnected) => self.state = State::Idle,
            }
        }
        if let State::Saving(_) = &self.state {
            if session.is_working(KEY) {
                ctx.request_repaint_after(LOOK);
            } else {
                // Only one tool can have work going.
                self.state = State::Idle;
                self.outcome = Some(Outcome::bad(
                    "Not saved: another tool needed the clip. Save it again.",
                ));
            }
        }
    }

    fn start(&mut self, session: &mut Session, film: Arc<Film>, path: PathBuf) {
        self.state = State::Idle;
        let target = match Target::new(path) {
            Ok(target) => target,
            Err(why) => {
                self.outcome = Some(Outcome::bad(why));
                return;
            }
        };
        let drawn = Arc::new(AtomicUsize::new(0));
        self.state = State::Saving(Saving {
            name: target.name(),
            drawn: drawn.clone(),
            all: film.frames(),
        });
        self.outcome = None;
        session.start_work(Work::new(KEY, move |video, is_wanted| {
            target.save(&film, video, is_wanted, &drawn)
        }));
    }

    fn cancel(&mut self, session: &mut Session) {
        session.stop_work(KEY);
        self.state = State::Idle;
        self.outcome = Some(Outcome::good(
            "Cancelled. Nothing was saved.".into(),
            Vec::new(),
        ));
    }

    fn choose(&mut self, ui: &mut Ui, session: &Session) {
        let choices = &mut self.choices;
        if let Some(part) = model::part(session) {
            ui.radio_value(&mut choices.whole, false, part);
            ui.radio_value(&mut choices.whole, true, "All of the clip");
            ui.add_space(4.0);
        }
        ui.checkbox(&mut choices.words, "Show names and the time");
        ui.checkbox(&mut choices.axes, "Show the axes");
        ui.add_space(4.0);
    }
}

impl Plugin for SaveFilm {
    fn key(&self) -> &'static str {
        KEY
    }

    fn name(&self) -> &'static str {
        "Video with the track"
    }

    fn about(&self) -> &'static str {
        "Save the clip as a video with the track drawn on it."
    }

    fn search(&self) -> &'static str {
        "export film movie mp4 share overlay record path points"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        // The panel has the button that stops it.
        model::why_not(session).filter(|_| matches!(self.state, State::Idle))
    }

    fn hint(&self, _session: &Session) -> String {
        match self.state {
            State::Saving(_) => "You can go on working while the video is saved.".into(),
            _ => "Choose what to draw, then save the video.".into(),
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        self.go_on(canvas, session);
        if canvas.is_active {
            return;
        }
        // The panel is not there to say it.
        let top = Point::new(session.clip.width as f64 / 2.0, 0.0);
        if let State::Saving(saving) = &self.state {
            let percent = (100.0 * saving.part()).floor();
            canvas.label(top, &format!("Saving the video: {percent} %"));
        } else if let Some(outcome) = &mut self.outcome {
            let ctx = canvas.painter().ctx().clone();
            let now = ctx.input(|i| i.time);
            let left = *outcome.since.get_or_insert(now) + STAYS - now;
            if !outcome.is_seen && (outcome.is_bad || left > 0.0) {
                canvas.label(top, &outcome.said);
                ctx.request_repaint_after(Duration::from_secs_f64(left.max(STAYS / 10.0)));
            }
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let p = palette(ui);
        if let State::Saving(saving) = &self.state {
            ui.label(format!("Saving {}", saving.name));
            let drawn = saving.drawn.load(Ordering::Relaxed);
            let text = format!("{drawn} of {} pictures", saving.all);
            ui.add(ProgressBar::new(saving.part()).text(text));
            let hint = "Nothing is left behind.";
            if ui.button("Cancel saving").on_hover_text(hint).clicked() {
                self.cancel(session);
            }
            let note = "Opening another clip or closing the window stops it.";
            ui.label(RichText::new(note).size(13.0));
            return;
        }
        let is_idle = matches!(self.state, State::Idle);
        ui.add_enabled_ui(is_idle, |ui| self.choose(ui, session));
        let can_save = is_idle && session.is_settled();
        let button = ui.add_enabled(can_save, Button::new("Save the video…"));
        if button.clicked() {
            self.state = State::Pressed;
            self.outcome = None;
        }
        if let Some(outcome) = &mut self.outcome {
            outcome.is_seen = true;
            let text = RichText::new(&outcome.said);
            ui.label(if outcome.is_bad {
                text.color(p.on_alert)
            } else {
                text
            });
            for note in &outcome.notes {
                ui.label(note);
            }
        }
        ui.add_space(4.0);
        let of_places = model::to_check(session);
        let kind = "The video is an MP4 that most web browsers cannot play. VLC can.";
        let is_changed = !session.effects().is_empty();
        let original = "The video shows the original picture, and not the changed one.";
        let original = is_changed.then_some(original);
        for note in of_places
            .as_deref()
            .into_iter()
            .chain(original)
            .chain([kind])
        {
            ui.label(RichText::new(note).size(13.0));
        }
    }

    fn hear(&mut self, _session: &mut Session, answer: Result<Answer, String>) {
        let State::Saving(saving) = std::mem::take(&mut self.state) else {
            return;
        };
        self.outcome = Some(match answer {
            Ok(answer) => {
                let notes = answer.downcast_ref::<Vec<String>>().cloned();
                Outcome::good(format!("Saved {}.", saving.name), notes.unwrap_or_default())
            }
            Err(why) => Outcome::bad(why),
        });
    }
}

#[cfg(test)]
mod tests;
