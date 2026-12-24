//! Four corners of a real rectangle, for a camera that was not square-on.

use super::corrected::{Preview, percent, warn};
use super::{Canvas, Plugin, Touch};
use crate::model::{Session, Straightened, Unit, in_order};
use crate::ui::{main_button_if, unit_menu};
use eframe::egui::{Id, Key, RichText, TextEdit, TextureId, Ui, Vec2};
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;

#[derive(Default)]
pub struct TiltedCamera {
    /// As clicked, until the fourth puts them in order.
    corners: Vec<Point>,
    width: String,
    height: String,
    unit: Unit,
    /// The last corner has just been placed, so a number is next.
    wants_width: bool,
    problem: Option<String>,
    picture: Option<(TextureId, Vec2)>,
}

impl TiltedCamera {
    fn add(&mut self, at: Point) {
        self.problem = None;
        if self.corners.len() < 4 {
            self.corners.push(at);
        }
        if let Some(corners) = self.four() {
            self.corners = in_order(corners).to_vec();
            self.wants_width = true;
        }
    }

    fn four(&self) -> Option<[Point; 4]> {
        self.corners.as_slice().try_into().ok()
    }

    /// The typed width and height and the unit of both, or what to type.
    fn size(&self) -> Result<((f64, f64), Unit), String> {
        if self.width.trim().is_empty() || self.height.trim().is_empty() {
            return Err("Type the real width and height, as they stand on the video.".into());
        }
        let (width, unit) = self.unit.read(&self.width)?;
        let (height, other) = self.unit.read(&self.height)?;
        let height = other.turn(height, unit);
        let height = height.ok_or("Type a width and a height that are more alike.")?;
        Ok(((width, height), unit))
    }

    /// Whether Enter was pressed in the last of the two boxes that still had to be filled.
    fn ask_size(&mut self, ui: &mut Ui) -> bool {
        let mut entered = false;
        ui.horizontal_wrapped(|ui| {
            let box_for = |ui: &mut Ui, name: &str, text: &mut String| {
                ui.label(name);
                let field = TextEdit::singleline(text)
                    .id(Id::unique(("rectangle", name)))
                    .desired_width(56.0);
                let named = format!("{name} of the rectangle");
                ui.add(field).accessible_name(named)
            };
            let width = box_for(ui, "Width", &mut self.width);
            let height = box_for(ui, "Height", &mut self.height);
            if std::mem::take(&mut self.wants_width) {
                width.request_focus();
            }
            let enter = ui.input(|i| i.key_pressed(Key::Enter));
            if width.lost_focus() && enter && self.height.trim().is_empty() {
                height.request_focus();
            } else {
                entered = enter && (width.lost_focus() || height.lost_focus());
            }
            unit_menu(ui, "Unit of the rectangle", 48.0, &mut self.unit);
        });
        entered
    }

    fn start_again(&mut self) {
        *self = Self {
            picture: self.picture,
            unit: self.unit,
            ..Self::default()
        };
    }

    fn preview(&self, ui: &mut Ui, session: &Session, found: &Straightened, size: (f64, f64)) {
        let (w, h) = size;
        let mut line = self.corners.clone();
        line.extend(self.corners.first());
        let preview = Preview {
            picture: self.picture,
            size: (session.clip.width as f64, session.clip.height as f64),
            mapping: &found.mapping,
            around: [Point::new(-w, -h), Point::new(2.0 * w, 2.0 * h)],
            line: &line,
        };
        ui.label(RichText::new("As it would be measured").strong());
        if !preview.show(ui) {
            warn(
                ui,
                "None of the picture can be shown like this. Check the corners.",
            );
        }
    }
}

/// How sure it is, and what changes with it.
fn explain(ui: &mut Ui, session: &Session, found: &Straightened) {
    let [middle, corner] = found.errors.map(percent);
    ui.label(format!(
        "Judging by your clicks, lengths could be out by {middle} in the middle of the \
         rectangle, by {corner} at its corners, and by more further out. That leaves out a \
         wrong width or height, and anything nearer to the camera or further away than the \
         rectangle."
    ));
    ui.label(
        "The video itself will look the same. Only what is measured on it changes. The x axis \
         runs along the bottom of the rectangle.",
    );
    let now = &session.project().calibration;
    if let Some(Scale::Line { .. }) = now.scale {
        ui.label("The rectangle takes the place of the length that you set.");
    }
    if !now.marks_between.is_empty() {
        ui.label("The marks along the ruler will not be used any more.");
    }
    if now.angle != 0.0 && !session.has_rectangle() {
        ui.label("The axes will not be tilted any more. You can turn them again afterwards.");
    }
}

impl Plugin for TiltedCamera {
    fn key(&self) -> &'static str {
        "tilt"
    }

    fn name(&self) -> &'static str {
        "My camera was not square-on"
    }

    fn about(&self) -> &'static str {
        "Correct a tilted view with the four corners of something rectangular."
    }

    fn search(&self) -> &'static str {
        "tilted perspective angle rectangle corners skew keystone slanted distortion straighten"
    }

    fn enter(&mut self, session: &mut Session) {
        if let Some(Scale::Rectangle {
            corners,
            width,
            height,
        }) = session.project().calibration.scale
        {
            self.corners = corners.to_vec();
            let typed = match session.unit() {
                Some(unit) => {
                    self.unit = unit;
                    [width, height].map(|length| length.to_string())
                }
                // Without its unit, it would be taken for a length in the one on the menu.
                None => {
                    let unit = session.project().calibration.unit();
                    [width, height].map(|length| format!("{length} {unit}"))
                }
            };
            [self.width, self.height] = typed;
        }
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn hint(&self, _session: &Session) -> String {
        match self.corners.len() {
            0 => "Click the four corners of something that is really a rectangle, such as a \
                  door or a poster, as near to the motion as you can."
                .into(),
            4 => "Type its real width and height. Drag a corner to move it.".into(),
            n => format!("Click the next corner. {n} of 4 are placed."),
        }
    }

    fn takes_touches(&self) -> bool {
        self.corners.len() < 4
    }

    fn touch(&mut self, _session: &mut Session, touch: Touch) {
        match touch {
            Touch::Click { at, .. } | Touch::Drop { to: at, .. } => self.add(at),
            Touch::Drag { .. } => {}
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        self.picture = canvas.picture();
        if !canvas.is_active {
            if let Some(Scale::Rectangle {
                corners,
                width,
                height,
            }) = session.project().calibration.scale
            {
                outline(canvas, &corners);
                let unit = session.project().calibration.unit();
                name_sides(
                    canvas,
                    &corners,
                    [width, height].map(|v| format!("{v} {unit}")),
                );
            }
            return;
        }
        if let Some(corners) = self.four() {
            outline(canvas, &corners);
            name_sides(canvas, &corners, ["Width", "Height"].map(String::from));
        } else {
            for ends in self.corners.windows(2) {
                canvas.line(ends[0], ends[1]);
            }
            if let (Some(last), Some(aim)) = (self.corners.last(), canvas.aim) {
                canvas.line(*last, aim);
            }
        }
        let mut held = None;
        for (k, corner) in self.corners.iter_mut().enumerate() {
            let grip = canvas.handle(&format!("Corner {} of the rectangle", k + 1), *corner);
            if let Some(to) = grip.to {
                *corner = to;
                self.problem = None;
            }
            if grip.is_held {
                held = Some(*corner);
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
        if let Some(corners) = self.four() {
            let entered = self.ask_size(ui);
            let size = self.size();
            let found = size.clone().and_then(|(size, unit)| {
                let found = session.straightened(corners, size, unit)?;
                Ok((size, unit, found))
            });
            let use_it = main_button_if(ui, found.is_ok(), "Use this rectangle").clicked();
            match &found {
                Ok((size, _, found)) => {
                    self.preview(ui, session, found, *size);
                    explain(ui, session, found);
                }
                Err(why) if size.is_ok() => warn(ui, why),
                Err(why) => {
                    ui.label(why);
                }
            }
            if let (true, Ok((size, unit, _))) = (use_it || entered, found) {
                self.problem = session.set_rectangle(corners, size, unit).err();
            }
        } else {
            ui.label("It has to lie flat in the plane that the motion is in, or close to it.");
        }
        if !self.corners.is_empty() && ui.button("Place the corners again").clicked() {
            self.start_again();
        }
        if session.has_rectangle() {
            let button = ui.button("Remove the rectangle");
            let hint = "Lengths will be in pixels until you set one.";
            if button.on_hover_text(hint).clicked() {
                self.problem = session.remove_rectangle().err();
            }
        }
    }
}

fn outline(canvas: &Canvas<'_>, corners: &[Point; 4]) {
    for k in 0..4 {
        canvas.line(corners[k], corners[(k + 1) % 4]);
    }
}

/// On the bottom side and the left one.
fn name_sides(canvas: &Canvas<'_>, corners: &[Point; 4], [width, height]: [String; 2]) {
    let middle = |a: Point, b: Point| (a + b) * 0.5;
    canvas.label(middle(corners[0], corners[1]), &width);
    canvas.label(middle(corners[0], corners[3]), &height);
}
