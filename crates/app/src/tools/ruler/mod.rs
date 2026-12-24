//! Several marks along one ruler, which also show how the picture is bent or tilted.

use super::corrected::{Preview, percent, warn};
use super::{Canvas, Plugin, Touch};
use crate::model::{Graduated, Session, Unit};
use crate::ui::{main_button_if, unit_menu};
use eframe::egui::{Id, Key, RichText, TextEdit, TextureId, Ui, Vec2};
use tracker_core::calibration::{MARKS_ADVICE, Scale};
use tracker_core::geom::Point;

/// More would only hide the ruler.
const MOST: usize = 50;

#[derive(Default)]
pub struct RulerMarks {
    /// In the order of the clicks.
    marks: Vec<Point>,
    spacing: String,
    unit: Unit,
    problem: Option<String>,
    picture: Option<(TextureId, Vec2)>,
}

impl RulerMarks {
    /// Whether Enter was pressed in the box.
    fn ask_spacing(&mut self, ui: &mut Ui) -> bool {
        ui.label("Real distance from each mark to the next");
        let mut entered = false;
        ui.horizontal(|ui| {
            let field = TextEdit::singleline(&mut self.spacing)
                .id(Id::unique("distance between marks"))
                .hint_text("e.g. 10")
                .desired_width(56.0);
            let field = ui.add(field).accessible_name("Distance between marks");
            entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            unit_menu(ui, "Unit between marks", 48.0, &mut self.unit);
        });
        entered
    }

    fn found(&self, session: &Session) -> Result<(f64, Unit, Graduated), String> {
        let (spacing, unit) = self.unit.read(&self.spacing)?;
        let found = session.graduated(&self.marks, spacing, unit)?;
        Ok((spacing, unit, found))
    }

    /// Above the picture, which would push these out of a small window.
    fn start_again(&mut self, ui: &mut Ui, session: &mut Session) {
        ui.horizontal_wrapped(|ui| {
            if !self.marks.is_empty() {
                if ui.button("Take back the last mark").clicked() {
                    self.marks.pop();
                }
                if ui.button("Place the marks again").clicked() {
                    self.marks.clear();
                }
            }
            if session.ruler_marks().is_some() {
                let button = ui.button("Use only the two ends");
                let hint = "The marks between them are removed, and the picture is not corrected.";
                if button.on_hover_text(hint).clicked() {
                    self.problem = session.remove_marks().err();
                }
            }
        });
    }

    fn preview(&self, ui: &mut Ui, session: &Session, found: &Graduated) {
        let (w, h) = (session.clip.width as f64, session.clip.height as f64);
        let Some(Scale::Line { a, b, length }) = found.calibration.scale else {
            return;
        };
        // All of the picture, and some room for the parts that get larger.
        let half = Point::new(w, h) * (0.6 * length / a.distance(b));
        let middle = found.mapping.to_world(Point::new(w / 2.0, h / 2.0));
        let preview = Preview {
            picture: self.picture,
            size: (w, h),
            mapping: &found.mapping,
            around: [middle - half, middle + half],
            line: &[a, b],
        };
        ui.label(RichText::new("As it would be measured").strong());
        if !preview.show(ui) {
            warn(
                ui,
                "None of the picture can be shown like this. Check the marks.",
            );
        }
    }
}

/// How sure it is, and what changes with it.
fn explain(ui: &mut Ui, session: &Session, found: &Graduated) {
    for note in &found.notes {
        ui.label(note);
    }
    let [least, most] = found.errors.map(percent);
    let error = if least == most {
        least
    } else {
        format!("{least} to {most}")
    };
    ui.label(format!(
        "Judging by your clicks, lengths beside the ruler could be out by {error}, and by more \
         further away from it. That leaves out a wrong distance between the marks. {}",
        found.calibration.not_covered()
    ));
    ui.label("The video itself will look the same. Only what is measured on it changes.");
    match session.project().calibration.scale {
        Some(Scale::Rectangle { .. }) => {
            ui.label(
                "The ruler takes the place of the rectangle, so the tilt is no longer \
                 corrected with that.",
            );
        }
        Some(Scale::Line { .. }) if session.ruler_marks().is_none() => {
            ui.label("The ruler takes the place of the length that you set.");
        }
        _ => {}
    }
}

impl Plugin for RulerMarks {
    fn key(&self) -> &'static str {
        "ruler"
    }

    fn name(&self) -> &'static str {
        "Use marks along a ruler"
    }

    fn about(&self) -> &'static str {
        "Set the scale with several marks, which also show how the picture is bent or tilted."
    }

    fn search(&self) -> &'static str {
        "several graduations ticks metre stick rule calibration length lens tilt"
    }

    fn enter(&mut self, session: &mut Session) {
        self.unit = session.unit().unwrap_or_default();
        if let Some((marks, spacing)) = session.ruler_marks() {
            self.marks = marks;
            self.spacing = match session.unit() {
                Some(_) => spacing.to_string(),
                // Without its unit, it would be taken for a length in the one on the menu.
                None => format!("{spacing} {}", session.project().calibration.unit()),
            };
        }
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn hint(&self, _session: &Session) -> String {
        match self.marks.len() {
            0 => "Click a mark at one end of the ruler, then every next one at the same real \
                  distance, such as every 10 cm."
                .into(),
            MOST => "That is as many marks as it takes. Drag any of them to move it.".into(),
            1 => "Click the next mark along the ruler.".into(),
            n => format!("Click the next mark, or drag one to move it. {n} are placed."),
        }
    }

    fn takes_touches(&self) -> bool {
        self.marks.len() < MOST
    }

    fn touch(&mut self, _session: &mut Session, touch: Touch) {
        if let Touch::Click { at, .. } | Touch::Drop { to: at, .. } = touch {
            self.problem = None;
            self.marks.push(at);
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        self.picture = canvas.picture();
        if !canvas.is_active {
            if let Some((marks, _)) = session.ruler_marks() {
                ticks(canvas, &marks);
            }
            return;
        }
        let mut held = None;
        for (k, mark) in self.marks.iter_mut().enumerate() {
            let grip = canvas.handle(&format!("Mark {} on the ruler", k + 1), *mark);
            if let Some(to) = grip.to {
                *mark = to;
                self.problem = None;
            }
            if grip.is_held {
                held = Some(*mark);
            }
        }
        if let Some(at) = held {
            canvas.magnify(at);
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Some(why) = &self.problem {
            warn(ui, why);
        }
        ui.label(MARKS_ADVICE);
        if self.marks.len() < 2 {
            ui.label("Five marks are enough to correct the picture, and more are better.");
            self.start_again(ui, session);
        } else {
            let entered = self.ask_spacing(ui);
            let found = self.found(session);
            let use_it = main_button_if(ui, found.is_ok(), "Use these marks").clicked();
            self.start_again(ui, session);
            match &found {
                Ok((_, _, found)) => {
                    explain(ui, session, found);
                    self.preview(ui, session, found);
                }
                Err(why) if self.spacing.trim().is_empty() => {
                    ui.label(why);
                }
                Err(why) => warn(ui, why),
            }
            if let (true, Ok((spacing, unit, _))) = (use_it || entered, found) {
                self.problem = session.set_marks(&self.marks, spacing, unit).err();
            }
        }
    }
}

/// A short stroke across the ruler at each mark but the ends, which the line has already.
fn ticks(canvas: &Canvas<'_>, marks: &[Point]) {
    const HALF: f32 = 4.0;
    for near in marks.windows(3) {
        let way = near[2] - near[0];
        let across = Point::new(-way.y, way.x) * (1.0 / way.length());
        let by = across * f64::from(HALF / canvas.scale());
        canvas.line(near[1] - by, near[1] + by);
    }
}
