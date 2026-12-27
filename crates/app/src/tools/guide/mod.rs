//! Guided practicals: one step after another, from the clip to a result with its ±.
//!
//! The practicals themselves are in the core, one file each, in `practicals/`. Nothing here
//! knows any of them by name but [`momentum`], which has two objects and no curve. Every step
//! is done in its usual place, and the guide only looks at the project to see how far it is.

mod model;
mod momentum;
mod words;

use super::Plugin;
use crate::model::{Kind, Session, Step, Way, curve_name};
use crate::ui::theme::{is_short, palette};
use crate::ui::{CallBack, main_button};
use eframe::egui::{Align, CollapsingHeader, RichText, TextEdit, Ui};
use model::{Guide, Kept, Now, Stage, Whole, is_doubtful, read, read_known, small_doubts, whole};
use tracker_core::notation::{self, written};
use tracker_core::practicals::momentum as collision;
use tracker_core::practicals::{ALL, FILM, Practical};

/// A box to type in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Value,
    Half,
    Known,
}

/// What has been typed and is not in the project, or not yet.
struct Typed {
    into: Field,
    text: String,
    refused: Option<String>,
}

#[derive(Default)]
pub struct Guided {
    typed: Vec<Typed>,
    /// The step that the student was last sent away to do.
    sent: Option<Stage>,
    /// The student wants no more of it for now.
    is_left: bool,
    /// What is new is at the top of the panel, which may be scrolled down.
    wants_top: bool,
    /// Why the last change was not made.
    problem: Option<String>,
    momentum: momentum::Colliding,
}

impl Typed {
    /// Put it in the project. What cannot be read stays in its box, with the reason.
    fn take(&mut self, session: &mut Session, practical: &Practical) -> bool {
        let done = self.read(practical).and_then(|value| {
            let (into, label) = match self.into {
                Field::Value => (self.into, "a value for the practical"),
                Field::Half => (self.into, "the ± of a value"),
                Field::Known => (self.into, "a value to compare with"),
            };
            Guide::change(session, label, |own| {
                match into {
                    Field::Value => {
                        own.typed = value;
                        // It was the ± of that one.
                        own.half = value.map_or(0.0, |_| own.half);
                    }
                    Field::Half => own.half = value.unwrap_or(0.0),
                    Field::Known => own.known = value,
                }
                match own.typed {
                    None if own.half > 0.0 => Err("Type the value itself first.".into()),
                    Some(typed) if own.half >= typed => {
                        Err("The ± has to be smaller than the value.".into())
                    }
                    _ => Ok(()),
                }
            })
        });
        self.refused = done.err();
        self.refused.is_none()
    }

    /// `None` if the box is empty.
    fn read(&self, practical: &Practical) -> Result<Option<f64>, String> {
        let text = self.text.trim();
        if text.is_empty() || (self.into == Field::Half && text == "0") {
            return Ok(None);
        }
        let read = match (self.into, practical.typed) {
            (Field::Known, _) => read_known(practical, text),
            (_, None) => return Ok(None),
            (Field::Value, Some(typed)) => read(typed.kind, text, typed.example),
            (Field::Half, Some(typed)) => read(typed.kind, text, typed.example_half),
        };
        read.map(Some)
    }
}

impl Guided {
    /// Everything typed so far, with the value before its ±.
    fn take_all(&mut self, session: &mut Session) {
        if momentum::is_chosen(session) {
            self.momentum.take_all(session);
        }
        let guide = Guide::of(session).unwrap_or_default();
        let Some(practical) = guide.practical() else {
            return self.typed.clear();
        };
        self.typed.sort_by_key(|typed| typed.into as u8);
        self.typed
            .retain_mut(|typed| !typed.take(session, practical));
    }

    /// The same before the next clip, which starts with nothing that could not be read.
    fn all_taken(&mut self, session: &mut Session) -> Result<(), String> {
        self.take_all(session);
        let is_done = self.typed.is_empty();
        is_done.then_some(()).ok_or_else(|| words::REFUSED.into())
    }

    /// A box that shows what is saved until something is typed.
    fn field(&mut self, ui: &mut Ui, session: &mut Session, now: &Now, into: Field) {
        let practical = now.practical;
        let units = notation::now().units;
        let with = |value: f64, kind| {
            let turn = units.turn(unit(kind));
            written(&format!("{} {}", turn.value(value), turn.unit))
        };
        let compared = model::known_turn(practical);
        let known_example = model::known_example(practical);
        let (name, hint, saved) = match (into, practical.typed) {
            (Field::Known, _) => (
                format!("Compare {} with", practical.symbol),
                &*known_example,
                now.own
                    .known
                    .map(|known| written(&compared.value(known).to_string())),
            ),
            (_, None) => return,
            (Field::Value, Some(typed)) => (
                typed.name.to_owned(),
                typed.example,
                now.own.typed.map(|value| with(value, typed.kind)),
            ),
            (Field::Half, Some(typed)) => (
                format!("± on {}", typed.symbol),
                typed.example_half,
                Some(with(now.own.half, typed.kind)).filter(|_| now.own.half > 0.0),
            ),
        };
        let typed = self.typed.iter().find(|typed| typed.into == into);
        let mut text = typed.map_or_else(|| saved.unwrap_or_default(), |typed| typed.text.clone());
        let field = ui
            .horizontal_wrapped(|ui| {
                let label = ui.label(name);
                let field = TextEdit::singleline(&mut text)
                    .id_salt(("guide", into as u8, practical.key))
                    .hint_text(format!("e.g. {hint}"))
                    .desired_width(90.0);
                let field = ui.add(field).labelled_by(label.id);
                if into == Field::Known {
                    ui.label(&compared.unit);
                }
                field
            })
            .inner;
        if field.changed() {
            self.typed.retain(|typed| typed.into != into);
            self.typed.push(Typed {
                into,
                text,
                refused: None,
            });
        }
        if field.lost_focus() {
            self.take_all(session);
        }
        let refused = self.typed.iter().find(|typed| typed.into == into);
        if let Some(why) = refused.and_then(|typed| typed.refused.as_ref()) {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
    }

    fn choose(&mut self, ui: &mut Ui, session: &mut Session) {
        ui.label(RichText::new(words::NEEDS_ONE).strong());
        let all = ALL.iter().map(|one| (one.key, one.name, one.about));
        let last = (collision::KEY, collision::NAME, collision::ABOUT);
        for (key, name, about) in all.chain([last]) {
            ui.add_space(4.0);
            if ui.button(name).clicked() {
                self.problem = Guide::choose(session, Some(key)).err();
            }
            small(ui, about);
        }
    }

    /// Every step in a line, and what to do now in full.
    fn steps(&mut self, ui: &mut Ui, session: &mut Session, now: &Now) {
        let next = now.next();
        if next.is_empty() {
            return;
        }
        let weak = palette(ui).weak;
        // There the strip above says how far it is.
        let has_room = !is_short(ui);
        for (k, (stage, is_done)) in now.steps.iter().enumerate() {
            let name = format!("{}. {}", k + 1, words::name(*stage, now.practical));
            if next.contains(stage) {
                ui.label(RichText::new(name).strong());
                self.step(ui, session, now, *stage);
            } else if *is_done && has_room {
                ui.label(RichText::new(format!("{name}: done")).color(weak));
            } else if has_room {
                ui.label(RichText::new(name).color(weak));
            }
        }
    }

    fn step(&mut self, ui: &mut Ui, session: &mut Session, now: &Now, stage: Stage) {
        ui.label(words::task(stage, now.practical));
        if stage == Stage::Part {
            if now.misses {
                ui.label(RichText::new(words::MISSES).color(palette(ui).on_alert));
            } else {
                ui.label(words::ONLY_THIS);
            }
        }
        if let Some(place) = stage.place()
            && main_button(ui, words::go(stage)).clicked()
        {
            self.sent = Some(stage);
            session.go_to(place);
        }
        if stage == Stage::Curve {
            self.curves(ui, session, now.practical);
        }
        if stage == Stage::Typed {
            self.field(ui, session, now, Field::Value);
            self.field(ui, session, now, Field::Half);
        }
        ui.add_space(6.0);
    }

    fn curves(&mut self, ui: &mut Ui, session: &mut Session, practical: &Practical) {
        for model in practical.curves {
            let name = format!("Fit “{}”", curve_name(*model));
            if ui.button(name).clicked() {
                session.draw(Kind::Position, Way::from(practical.axis));
                session.set_curve(Some(*model));
                self.wants_top = true;
            }
        }
        // Why the last one came to nothing.
        if let Some((_, Err(why))) = session.fit() {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
    }

    /// The result, how it compares, and everything that speaks against it.
    fn result(&mut self, ui: &mut Ui, session: &mut Session, now: &Now) {
        let alert = palette(ui).on_alert;
        let practical = now.practical;
        let found = match &now.found {
            Some(Ok(found)) => found,
            Some(Err(why)) if now.next().is_empty() => {
                ui.label(RichText::new(why).color(alert));
                return;
            }
            _ => return,
        };
        let this = now.kept(session).ok();
        let clips: Vec<Kept> = now.own.earlier.iter().cloned().chain(this).collect();
        let average = whole(&clips);
        let shown = average.clone().unwrap_or_else(|| Whole {
            result: found.measured(),
            misses: found.misses,
            limit: found.limit(),
            is_doubtful: is_doubtful(session, practical),
            may_be_small: !small_doubts(session).is_empty(),
            count: 1,
            is_from_clips: true,
            shared: 0.0,
        });
        let told = words::result(practical, shown.result, shown.misses);
        ui.label(RichText::new(told).size(17.0));
        if average.is_some() {
            ui.label(format!("This is the average of {} clips.", shown.count));
        } else if !now.own.earlier.is_empty() {
            ui.label("This is from the clip that is open.");
        }
        // Beside the result, as no ± tells of it.
        if practical.reads_length() {
            small(ui, session.left_out().unwrap_or_default());
        }

        let mut warnings = found.remarks.clone();
        let (alerts, notes): (Vec<_>, Vec<_>) =
            session.remarks().into_iter().partition(|r| r.is_warning);
        warnings.extend(alerts.into_iter().map(|remark| remark.text));
        if average.is_some() {
            warnings.extend(words::of_clips(&clips));
        }
        self.field(ui, session, now, Field::Known);
        if let Some(known) = now.own.known {
            let has_warnings = !warnings.is_empty();
            let told = words::comparison(practical, &shown, known, has_warnings);
            ui.label(RichText::new(told).strong());
        }
        for warning in warnings {
            ui.label(RichText::new(warning).color(alert));
        }
        for note in notes {
            small(ui, &note.text);
        }
        if let Some(told) = words::exact(now).filter(|_| !shown.misses) {
            small(ui, &told);
        }
        if average.is_some() {
            let earlier = now.own.earlier.len();
            small(ui, &words::small_clips(&clips, earlier).unwrap_or_default());
            small(ui, &words::average(practical, &shown));
            small(ui, words::NOT_IN_IT);
        }
    }

    /// Below what there is to do, as it is long.
    fn how(&mut self, ui: &mut Ui, session: &mut Session, now: &Now) {
        if !matches!(now.found, Some(Ok(_))) {
            return;
        }
        let practical = now.practical;
        ui.add_space(4.0);
        CollapsingHeader::new("How it was worked out")
            .default_open(!is_short(ui))
            .show(ui, |ui| {
                ui.label(RichText::new(practical.equation).strong());
                small(ui, practical.how);
                small(ui, &session.about_uncertainties());
            });
        if now.is_done(Stage::Typed) {
            self.field(ui, session, now, Field::Value);
            self.field(ui, session, now, Field::Half);
        }
    }

    /// The clips of this practical, and the way to the next one.
    fn clips(&mut self, ui: &mut Ui, session: &mut Session, now: &Now) {
        let this = now.kept(session);
        if !now.own.earlier.is_empty() {
            ui.separator();
            let all = now.own.earlier.iter().chain(this.as_ref().ok());
            for (k, clip) in all.enumerate() {
                self.clip(ui, session, now, k, clip);
            }
            small(ui, words::EARLIER);
        }
        if matches!(now.found, Some(Ok(_))) {
            let button = ui.add_enabled(this.is_ok(), eframe::egui::Button::new("Do it again"));
            let hint = "Open the next video of the same practical. Its result is averaged with \
                        this one.";
            if button.on_hover_text(hint).clicked() {
                let next = self.all_taken(session);
                let next = next.and_then(|()| Guide::and_this(session));
                let asked = next.and_then(|next| session.ask_for_another(model::KEY, &next));
                self.problem = asked.err();
                // The dialog opens in the next frame.
                ui.ctx().request_repaint();
            }
            if let Err(why) = this {
                small(ui, &why);
            }
        } else if !now.own.earlier.is_empty() {
            // Or a wrong clip would be the end of the list.
            let button = ui.button("Take another video instead");
            let hint = "The results of the clips before this one are kept.";
            if button.on_hover_text(hint).clicked() {
                let same = self.all_taken(session).and_then(|()| Guide::of(session));
                let same = same.map(Guide::without_this);
                let asked = same.and_then(|same| session.ask_for_one_instead(model::KEY, &same));
                self.problem = asked.err();
                ui.ctx().request_repaint();
            }
        }
    }

    fn clip(&mut self, ui: &mut Ui, session: &mut Session, now: &Now, k: usize, clip: &Kept) {
        let mut counts = !clip.left_out;
        let name = match now.own.earlier.get(k) {
            Some(_) => format!("Clip {}", k + 1),
            None => format!("Clip {}, open now", k + 1),
        };
        let tick = ui.checkbox(&mut counts, name);
        let tick = tick.on_hover_text("Untick a clip to leave it out of the average.");
        if tick.changed() {
            let label = "which clips are averaged";
            let done = Guide::change(session, label, |own| {
                match own.earlier.get_mut(k) {
                    Some(clip) => clip.left_out = !counts,
                    None => own.this_left_out = !counts,
                }
                Ok(())
            });
            self.problem = done.err();
        }
        let result =
            tracker_core::geom::Measured::new(clip.value, clip.own.hypot(clip.shared * clip.value));
        let told = words::result(now.practical, result, clip.misses);
        small(ui, &format!("{told}, from {}", clip.clip));
        // Those of the open one are above.
        if now.own.earlier.get(k).is_some() {
            for warning in &clip.warnings {
                let warning = RichText::new(format!("Clip {}: {warning}", k + 1));
                ui.label(warning.size(13.0).color(palette(ui).on_alert));
            }
            for doubt in &clip.doubts {
                small(ui, &format!("Clip {}: {doubt}", k + 1));
            }
        }
    }

    fn ways_out(&mut self, ui: &mut Ui, session: &mut Session) {
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui.button("Other practicals").clicked() {
                self.take_all(session);
                self.typed.clear();
                self.problem = Guide::choose(session, None).err();
            }
            let button = ui.button("Leave the guide");
            let hint = "Everything stays as it is. Find the guide again under Tools.";
            if button.on_hover_text(hint).clicked() {
                self.is_left = true;
                session.put_away();
            }
        });
    }
}

fn unit(kind: tracker_core::practicals::Kind) -> &'static str {
    match kind {
        tracker_core::practicals::Kind::Length => "m",
        tracker_core::practicals::Kind::Mass => "kg",
    }
}

fn small(ui: &mut Ui, text: &str) {
    if !text.is_empty() {
        ui.label(RichText::new(text).size(13.0));
    }
}

fn film(ui: &mut Ui, practical: &Practical) {
    CollapsingHeader::new("Hints for filming").show(ui, |ui| {
        for hint in practical.film.iter().chain(FILM) {
            small(ui, &format!("• {hint}"));
        }
    });
}

impl Plugin for Guided {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Guided practical"
    }

    fn about(&self) -> &'static str {
        "Be led step by step: free fall, a pendulum, a mass on a spring or momentum."
    }

    fn search(&self) -> &'static str {
        "experiment gravity lab help oscillation bounce drop constant start \
         trolley momentum conservation"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        Guide::of(session).err()
    }

    fn enter(&mut self, _session: &mut Session) {
        self.is_left = false;
        self.sent = None;
        self.momentum.enter();
        self.wants_top = true;
    }

    fn leave(&mut self, session: &mut Session) {
        // Escape and a click elsewhere come here before the box says that it is left.
        self.take_all(session);
        self.typed.clear();
        self.problem = None;
        if momentum::is_chosen(session) {
            return self.momentum.leave(session);
        }
        // Who closes it to do the step in hand is on the way as well.
        self.sent = self
            .sent
            .or_else(|| Now::of(session)?.next().first().copied());
    }

    fn go_along(&self, session: &mut Session, is_instead: bool) {
        Guide::go_along(session, is_instead);
    }

    fn hint(&self, session: &Session) -> String {
        if momentum::is_chosen(session) {
            return self.momentum.hint(session);
        }
        match Now::of(session) {
            None => "Choose one. You can leave the guide at any time and lose nothing.".into(),
            Some(now) => match now.next().first() {
                Some(stage) => {
                    let place = now.steps.iter().position(|(s, _)| s == stage);
                    let place = place.map_or(0, |place| place + 1);
                    let name = words::name(*stage, now.practical);
                    format!("Step {place} of {}: {name}.", now.steps.len())
                }
                None => "All steps are done. Read what stands beside the result too.".into(),
            },
        }
    }

    fn calls_back(&self, session: &Session) -> Option<CallBack> {
        if momentum::is_chosen(session) {
            return (!self.is_left).then(|| self.momentum.calls_back(session));
        }
        let now = Now::of(session).filter(|_| !self.is_left)?;
        let is_done = self.sent.is_some_and(|stage| now.is_done(stage));
        // The object comes right after the length, and the strip above the video says how it
        // is done. The guide would only send the student back here.
        let is_there = now.next().first() == Some(&Stage::Object) && session.step() == Step::Object;
        let is_next = is_done && !is_there;
        Some(CallBack {
            name: if is_next { "Next step" } else { "Guide" },
            hint: "Go back to the guided practical.",
            is_next,
        })
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        if std::mem::take(&mut self.wants_top) {
            ui.scroll_to_cursor(Some(Align::TOP));
        }
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        if momentum::is_chosen(session) {
            self.momentum.panel(ui, session);
            return self.ways_out(ui, session);
        }
        let Some(now) = Now::of(session) else {
            return self.choose(ui, session);
        };
        ui.label(RichText::new(now.practical.name).strong());
        self.result(ui, session, &now);
        self.steps(ui, session, &now);
        if !now.is_done(Stage::Object) {
            film(ui, now.practical);
        }
        self.clips(ui, session, &now);
        self.how(ui, session, &now);
        self.ways_out(ui, session);
    }
}

#[cfg(test)]
mod tests;
