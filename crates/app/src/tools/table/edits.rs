//! What the "Edit" menu of the table does: a note, a typed place, and changes to the points
//! in the rows chosen. The table itself says which frames that is about.

use crate::model::{Among, Placing, Session, tidy_unit};
use crate::ui::short_name;
use crate::ui::theme::palette;
use crate::ui::{is_meant, main_button};
use eframe::egui::{
    Button, Context, Frame, Grid, Id, Key, Modal, Response, RichText, TextEdit, Ui, vec2,
};
use std::collections::BTreeSet;
use tracker_core::project::LONGEST;

/// More than any number needs.
const LONGEST_NUMBER: usize = 40;

#[derive(Default)]
pub struct Edits {
    form: Option<Open>,
    /// What came of the last change, and the state of the project that it is about.
    told: Option<(u64, String)>,
    /// Points that the menu has just changed.
    changed: Option<BTreeSet<usize>>,
}

/// What came of a form that has just closed.
pub enum Done {
    Nothing,
    Note,
    /// The points in these frames have changed.
    Points(BTreeSet<usize>),
}

/// A form over the window, and what the project was when it opened.
struct Open {
    revision: u64,
    object: u32,
    form: Form,
    problem: Option<String>,
    /// It has just been opened, so the keyboard goes to it.
    is_new: bool,
}

enum Form {
    Note {
        frame: usize,
        text: String,
    },
    Place {
        frame: usize,
        typed: Placing,
    },
    Shift {
        frames: BTreeSet<usize>,
        by: [String; 2],
    },
    Delete {
        frames: BTreeSet<usize>,
    },
}

/// What was pressed in a form.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pressed {
    Yes,
    Cancel,
}

impl Edits {
    /// What came of the last change, until the next.
    pub fn told(&self, session: &Session) -> Option<&str> {
        let (revision, told) = self.told.as_ref()?;
        (*revision == session.revision()).then_some(told)
    }

    fn tell(&mut self, session: &Session, told: String) {
        self.told = Some((session.revision(), told));
    }

    /// Whether a form is open, also one that is drawn from the next drawing on.
    pub fn is_open(&self) -> bool {
        self.form.is_some()
    }

    fn open(&mut self, session: &mut Session, form: Form) {
        // What it says about a frame has to stay true of the one on show.
        session.pause();
        if let Form::Note { frame, .. } | Form::Place { frame, .. } = &form {
            session.show(*frame);
        }
        self.form = Some(Open {
            revision: session.revision(),
            object: session.chosen_object().number,
            form,
            problem: None,
            is_new: true,
        });
    }

    /// Ask before the points in these frames go, if there are any.
    pub fn ask_to_delete(&mut self, session: &mut Session, frames: BTreeSet<usize>) {
        if session.is_settled() && session.among(&frames).points > 0 {
            self.open(session, Form::Delete { frames });
        }
    }

    pub fn menu(&mut self, ui: &mut Ui, session: &mut Session, frames: BTreeSet<usize>) {
        if !session.is_settled() {
            ui.label("Wait until tracking has finished.");
            return;
        }
        let frame = session.frame();
        let (is_used, has_note) = (session.uses(frame), session.note(frame).is_some());
        let face = match has_note {
            true => format!("Change the note at frame {frame}…"),
            false => format!("Write a note at frame {frame}…"),
        };
        if item(ui, is_used, face).clicked() {
            let text = session.note(frame).unwrap_or_default().to_owned();
            self.open(session, Form::Note { frame, text });
        }
        if item(ui, is_used, format!("Type the position at frame {frame}…")).clicked() {
            let typed = session.placing(frame);
            self.open(session, Form::Place { frame, typed });
        }
        if !is_used {
            ui.label("This frame is not in the part you use.");
        }
        ui.separator();
        let Among { points, left_out } = session.among(&frames);
        let of = of_object(session);
        if points == 0 {
            ui.label(format!("No point{of} in the rows you chose."));
            return;
        }
        let counted = |n: usize| match (n, points) {
            (_, 1) => {
                let mut frames = frames.iter();
                let has_point = |f: &&usize| session.object().marks.contains_key(f);
                let at = frames.find(has_point).copied().unwrap_or(frame);
                format!("the point{of} at frame {at}")
            }
            (1, _) => format!("1 point{of}"),
            _ => format!("{n} points{of}"),
        };
        let used = points - left_out;
        let shift = item(ui, true, format!("Move {}…", counted(points)));
        let leave = (used > 0).then(|| item(ui, true, format!("Leave out {}", counted(used))));
        let take = (left_out > 0).then(|| {
            let face = format!("Take back {}", counted(left_out));
            item(ui, true, face)
        });
        let delete = item(ui, true, format!("Delete {}…", counted(points)));
        let is_out = leave.is_some_and(|button| button.clicked());
        if is_out || take.is_some_and(|button| button.clicked()) {
            let changed = session.leave_out(&frames, is_out);
            let told = match (is_out, changed) {
                (true, 1) => "1 point was left out of the results.".to_owned(),
                (true, n) => format!("{n} points were left out of the results."),
                (false, 1) => "1 point counts again.".to_owned(),
                (false, n) => format!("{n} points count again."),
            };
            self.tell(session, told);
            self.changed = Some(frames);
        } else if shift.clicked() {
            let by = ["0", "0"].map(str::to_owned);
            self.open(session, Form::Shift { frames, by });
        } else if delete.clicked() {
            self.ask_to_delete(session, frames);
        }
    }

    /// The form that is open. Returns what came of it once it closes.
    pub fn show(&mut self, ctx: &Context, session: &mut Session) -> Option<Done> {
        if let Some(frames) = self.changed.take() {
            return Some(Done::Points(frames));
        }
        let now = (session.revision(), session.chosen_object().number);
        let mut open = self.form.take()?;
        if (open.revision, open.object) != now || !session.is_settled() {
            // After an undo its numbers are about something else, and a redo must not bring
            // it back.
            return Some(Done::Nothing);
        }
        let frame = Frame::popup(&ctx.global_style()).inner_margin(16);
        let modal = Modal::new(Id::unique("change in the table")).frame(frame);
        let response = modal.show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 80.0).min(380.0));
            open.show(ui, session)
        });
        let pressed = response.inner;
        if pressed == Some(Pressed::Cancel) || response.should_close() {
            return Some(Done::Nothing);
        }
        if pressed.is_none() {
            self.form = Some(open);
            return None;
        }
        let done = match &open.form {
            Form::Note { frame, text } => {
                let had = session.note(*frame).is_some();
                session.write_note(*frame, text).map(|()| {
                    let has = session.note(*frame).is_some();
                    let told = match (had, has) {
                        (_, true) => Some(format!("Your note at frame {frame} is kept.")),
                        (true, false) => Some(format!("Your note at frame {frame} is gone.")),
                        (false, false) => None,
                    };
                    (told, Done::Note)
                })
            }
            Form::Place { frame, typed } => {
                let frames = BTreeSet::from([*frame]);
                let told = session.place_as_typed(*frame, typed);
                told.map(|told| (Some(told), Done::Points(frames)))
            }
            Form::Shift { frames, by: [x, y] } => {
                let told = session.shift_points(frames, [x, y]);
                told.map(|told| (Some(told), Done::Points(frames.clone())))
            }
            Form::Delete { frames } => {
                let told = match session.delete_points(frames) {
                    1 => "1 point was deleted. Undo brings it back.".to_owned(),
                    n => format!("{n} points were deleted. Undo brings them back."),
                };
                Ok((Some(told), Done::Nothing))
            }
        };
        match done {
            Ok((told, done)) => {
                if let Some(told) = told {
                    self.tell(session, told);
                }
                Some(done)
            }
            Err(why) => {
                open.problem = Some(why);
                open.is_new = true;
                self.form = Some(open);
                ctx.request_repaint();
                None
            }
        }
    }
}

fn item(ui: &mut Ui, is_on: bool, face: String) -> Response {
    let button = ui.add_enabled(is_on, Button::new(face));
    if button.clicked() {
        // Only a click with the mouse does that by itself.
        ui.close();
    }
    button
}

/// " of Ball", if there are others.
fn of_object(session: &Session) -> String {
    match session.has_several() {
        true => format!(" of {}", short_name(&session.object().name)),
        false => String::new(),
    }
}

impl Open {
    fn show(&mut self, ui: &mut Ui, session: &Session) -> Option<Pressed> {
        let is_new = std::mem::take(&mut self.is_new);
        let of = of_object(session);
        let unit = tidy_unit(session.project().calibration.unit());
        let (yes, is_entered) = match &mut self.form {
            Form::Note { frame, text } => {
                ui.heading(format!("Your note at frame {frame}"));
                let field = TextEdit::singleline(text)
                    .hint_text("Such as: leaves the hand")
                    .char_limit(LONGEST)
                    .desired_width(f32::INFINITY);
                let field = ui.add(field).accessible_name("Note");
                if is_new {
                    field.request_focus();
                }
                ("Keep note", is_entered(ui, &field))
            }
            Form::Place { frame, typed } => {
                ui.heading(format!("Position{of} at frame {frame}"));
                let hint = session.hand_at(typed).unwrap_or_default();
                let Placing { x, y, half } = typed;
                let fields = [("x", x, ""), ("y", y, ""), ("±", half, hint.as_str())];
                let is_entered = numbers(ui, fields, &unit, is_new);
                ui.label(small(
                    "It then counts as placed by hand. 19 of 20 such points should lie within ±. Leave \
                     ± empty for the error of a click.",
                ));
                ("Place it here", is_entered)
            }
            Form::Shift { frames, by: [x, y] } => {
                let points = session.among(frames).points;
                ui.heading(match points {
                    1 => format!("Move 1 point{of}"),
                    n => format!("Move {n} points{of}"),
                });
                let is_entered = numbers(ui, [("x", x, ""), ("y", y, "")], &unit, is_new);
                ui.label(small(
                    "Each moves by this much along the axes, and then counts as placed by hand.",
                ));
                ("Move", is_entered)
            }
            Form::Delete { frames } => {
                let points = session.among(frames).points;
                ui.heading(match points {
                    1 => format!("Delete 1 point{of}?"),
                    n => format!("Delete {n} points{of}?"),
                });
                ui.label(which(session, frames));
                let them = if points == 1 { "it" } else { "them" };
                ui.label(format!(
                    "Undo brings {them} back. To keep {them} but not use {them}, leave {them} out."
                ));
                ("Delete", false)
            }
        };
        if let Some(problem) = &self.problem {
            ui.label(RichText::new(problem).color(palette(ui).on_alert));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let button = main_button(ui, yes);
            let is_delete = matches!(self.form, Form::Delete { .. });
            if is_delete && is_new {
                button.request_focus();
            }
            let is_yes = is_meant(&button) || is_entered;
            let is_no = ui.button("Cancel").clicked();
            match (is_yes, is_no) {
                (true, _) => Some(Pressed::Yes),
                (_, true) => Some(Pressed::Cancel),
                _ => None,
            }
        })
        .inner
    }
}

fn small(text: &str) -> RichText {
    RichText::new(text).size(13.0)
}

fn is_entered(ui: &Ui, field: &Response) -> bool {
    field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}

/// A box for each number, with its unit and what counts if it is left empty. Returns whether Enter was pressed in one.
fn numbers<const N: usize>(
    ui: &mut Ui,
    fields: [(&str, &mut String, &str); N],
    unit: &str,
    is_new: bool,
) -> bool {
    let mut is_any = false;
    Grid::new("numbers").show(ui, |ui| {
        for (at, (name, text, hint)) in fields.into_iter().enumerate() {
            ui.label(name);
            let field = TextEdit::singleline(text)
                .hint_text(hint)
                .char_limit(LONGEST_NUMBER)
                .desired_width(110.0);
            // A grid gives no more room than it had before, so ask for it.
            let size = vec2(110.0, ui.spacing().interact_size.y);
            let field = ui
                .add_sized(size, field)
                .accessible_name(format!("{name} in {unit}"));
            ui.label(unit);
            ui.end_row();
            if is_new && at == 0 {
                field.request_focus();
            }
            is_any |= is_entered(ui, &field);
        }
    });
    is_any
}

/// The frames that points go from, as far as that fits on a line.
fn which(session: &Session, frames: &BTreeSet<usize>) -> String {
    let marks = &session.object().marks;
    let mut frames = frames.iter().filter(|frame| marks.contains_key(frame));
    let first = frames.next().copied().unwrap_or_default();
    match (frames.clone().count(), frames.next_back()) {
        (0, _) | (_, None) => format!("It is at frame {first}."),
        (1, Some(last)) => format!("They are at frames {first} and {last}."),
        (_, Some(last)) => format!("They are between frames {first} and {last}."),
    }
}
