//! Four corners of a real rectangle, for a camera that was not square-on.

use super::{Canvas, grid, handles, is_waiting, percent};
use crate::model::{Corrected, Session, Unit};
use crate::ui::{is_meant, main_button_if, say, unit_menu};
use eframe::egui::{Id, Key, TextEdit, Ui};
use tracker_core::calibration::{Scale, in_order};
use tracker_core::geom::Point;
use tracker_core::notation::written;

/// What no rectangle can put right. It belongs beside every result of one.
const PLANE: &str = "Only motion flat against the rectangle comes out right. Anything nearer to \
     the camera or further away stays wrong, and no ± shows it.";

/// On the side that the width is typed for. The axes count upwards from it.
const BOTTOM: &str = "Width (bottom)";

/// Room for a side, with its name.
const WIDTH: f32 = 120.0;

/// Width and height.
type Size = (f64, f64);

/// Corners of anything worth using are further apart than this, in pixels.
const SLIP: f64 = 3.0;

#[derive(Default)]
pub struct Rectangle {
    /// As clicked, until the fourth puts them in order. After that only the user changes
    /// which side is the width.
    corners: Vec<Point>,
    width: String,
    height: String,
    unit: Unit,
    /// The last corner has just been placed, so a number is next.
    wants_width: bool,
    /// How the picture would be measured, or why it cannot be.
    found: Option<Result<Corrected, String>>,
}

impl Rectangle {
    /// The one in use, to look at and to change.
    pub fn of(session: &Session) -> Self {
        let calibration = &session.project().calibration;
        let Some(Scale::Rectangle {
            corners,
            width,
            height,
        }) = calibration.scale
        else {
            return Self {
                unit: session.unit().unwrap_or_default(),
                ..Self::default()
            };
        };
        let unit = session.unit();
        let typed = |length: f64| match unit {
            Some(_) => written(&length.to_string()),
            // Without its unit, it would be taken for a length in the one on the menu.
            None => written(&format!("{length} {}", calibration.unit())),
        };
        Self {
            corners: corners.to_vec(),
            width: typed(width),
            height: typed(height),
            unit: unit.unwrap_or_default(),
            ..Self::default()
        }
    }

    pub fn hint(&self, session: &Session) -> String {
        if is_waiting(session, self.found.as_ref()) {
            return "Nothing changes before you press “Use this rectangle”.".into();
        }
        match self.corners.len() {
            0 => "Click the four corners of something rectangular.".into(),
            4 => "Type its real width and height. Drag a corner to move it.".into(),
            n => format!("Click the next corner. {n} of 4 are placed."),
        }
    }

    /// Whether it could be used and is not yet.
    pub fn is_kept(&self, session: &Session) -> bool {
        is_waiting(session, self.found.as_ref())
    }

    pub fn takes_more(&self) -> bool {
        self.corners.len() < 4
    }

    pub fn add(&mut self, at: Point) {
        // The second click of a double one is a slip.
        let is_slip = self.corners.last().is_some_and(|c| c.distance(at) < SLIP);
        if self.takes_more() && !is_slip {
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

    /// The typed width and height and the unit of both. `None` while one is missing.
    fn size(&self) -> Option<Result<(Size, Unit), String>> {
        if self.width.trim().is_empty() || self.height.trim().is_empty() {
            return None;
        }
        let read = || {
            let (width, unit) = self.unit.read(&self.width)?;
            let (height, other) = self.unit.read(&self.height)?;
            let height = other.turn(height, unit);
            let height = height.ok_or("Type a width and a height that are more alike.")?;
            Ok(((width, height), unit))
        };
        Some(read())
    }

    fn look(&mut self, session: &Session) {
        self.found = self.four().zip(self.size()).map(|(corners, size)| {
            let (size, unit) = size?;
            session.straightened(corners, size, unit)
        });
    }

    pub fn paint(&mut self, canvas: &Canvas<'_>, session: &Session) -> bool {
        self.look(session);
        if let Some(Ok(found)) = &self.found {
            grid::paint(canvas, found);
        }
        if let Some(corners) = self.four() {
            outline(canvas, &corners);
            let middle = |a: usize, b: usize| (corners[a] + corners[b]) * 0.5;
            canvas.label(middle(0, 1), BOTTOM);
            canvas.label(middle(0, 3), "Height");
        } else {
            // No handles yet. In a small window they would take clicks meant for a corner
            // close by.
            for corner in &self.corners {
                let at = canvas.to_screen(*corner);
                canvas.painter().circle_filled(at, 4.0, canvas.colour());
            }
            for ends in self.corners.windows(2) {
                canvas.line(ends[0], ends[1]);
            }
            if let (Some(last), Some(aim)) = (self.corners.last(), canvas.aim) {
                canvas.line(*last, aim);
            }
            return false;
        }
        let has_moved = handles(canvas, session, &mut self.corners, "Corner");
        if has_moved {
            self.look(session);
        }
        has_moved
    }

    /// Whether Enter was pressed in the last of the two boxes that still had to be filled.
    fn ask_size(&mut self, ui: &mut Ui) -> bool {
        let mut entered = false;
        ui.horizontal_wrapped(|ui| {
            let box_for = |ui: &mut Ui, name: &str, text: &mut String| {
                // A name at the end of a line would seem to have no box.
                if ui.available_size_before_wrap().x < WIDTH {
                    ui.end_row();
                }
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
            let button = ui.button("Turn width and height");
            let hint = "For when the wrong side in the picture says “Width (bottom)”.";
            if button.on_hover_text(hint).clicked() {
                self.corners.rotate_left(1);
            }
        });
        entered
    }

    /// Returns what came of a button that changes the project.
    pub fn panel(&mut self, ui: &mut Ui, session: &mut Session) -> Option<Result<(), String>> {
        let mut done = None;
        if let Some(corners) = self.four() {
            let entered = self.ask_size(ui);
            self.look(session);
            let is_ready = is_waiting(session, self.found.as_ref());
            let use_it = main_button_if(ui, is_ready, "Use this rectangle").clicked();
            match &self.found {
                Some(Ok(found)) => explain(ui, session, found),
                Some(Err(why)) => {
                    say(ui, why, true);
                }
                None => {
                    ui.label("Measure both sides of the real thing.");
                }
            }
            if let (true, Some(Ok((size, unit)))) = (is_ready && (use_it || entered), self.size()) {
                done = Some(session.set_rectangle(corners, size, unit));
            }
        } else {
            ui.label("A door, a poster or a board will do, as large as you can find. The motion has to be flat against it.");
        }
        ui.label(PLANE);
        ui.horizontal_wrapped(|ui| {
            if !self.corners.is_empty() && is_meant(&ui.button("Place the corners again")) {
                *self = Self {
                    unit: self.unit,
                    ..Self::default()
                };
            }
            if session.project().calibration.has_rectangle() {
                let button = ui.button("Remove the rectangle");
                let hint = "Lengths will be in pixels until you set one.";
                if is_meant(&button.on_hover_text(hint)) {
                    done = Some(session.remove_rectangle());
                }
            }
        });
        done
    }
}

/// What changes with it and how sure it is.
fn explain(ui: &mut Ui, session: &Session, found: &Corrected) {
    ui.label(
        "The grid shows squares on that surface. If they do not look right in the picture, \
         move a corner or check the two sides.",
    );
    if let Some(note) = found.note {
        ui.label(note);
    }
    let now = &session.project().calibration;
    if now.angle != 0.0 && found.calibration.angle == 0.0 {
        ui.label("The axes will run along the rectangle. You can turn them again.");
    }
    let [middle, corner] = found.errors.map(percent);
    ui.label(format!(
        "Going by your clicks, lengths could be out by {middle} in the middle of the rectangle \
         and {corner} at its corners. Further out it is more. The ± of your results allows for \
         this."
    ));
}

fn outline(canvas: &Canvas<'_>, corners: &[Point; 4]) {
    for k in 0..4 {
        canvas.line(corners[k], corners[(k + 1) % 4]);
    }
}

/// The one that lengths come from, as the line is shown.
pub fn paint_set(canvas: &Canvas<'_>, session: &Session) {
    if let Some(Scale::Rectangle { corners, .. }) = session.project().calibration.scale {
        outline(canvas, &corners);
    }
}
