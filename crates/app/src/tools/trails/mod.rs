//! What of each object's track the video shows, and labels beside its points.

mod model;

use super::{Canvas, Plugin};
use crate::model::{Listed, Session};
use crate::ui::is_meant;
use crate::ui::theme::palette;
use eframe::egui::{Button, ComboBox, DragValue, RichText, Ui};
use model::{COUNTS, Choice, Choices, Label, Reach};
use tracker_core::trail::Trail;

#[derive(Default)]
pub struct Trails {
    /// The number of the object that the panel is about, once one was chosen there.
    about: Option<u32>,
    /// How many of its labels are shown, and how many there would be.
    labels: Option<(usize, usize)>,
    /// Why the last change was not made.
    problem: Option<String>,
}

impl Trails {
    fn object(&self, session: &Session) -> Listed {
        let mut objects = session.objects().iter();
        let about = objects.find(|object| Some(object.number) == self.about);
        about.unwrap_or(session.chosen_object()).clone()
    }

    fn pick(&mut self, ui: &mut Ui, session: &Session, object: &Listed) {
        if !session.has_several() {
            return;
        }
        let mut chosen = object.number;
        ui.horizontal_wrapped(|ui| {
            ui.label("Track of");
            let menu = ComboBox::from_id_salt("object of the trail").truncate();
            let menu = menu.selected_text(object.name.as_str()).show_ui(ui, |ui| {
                for object in session.objects() {
                    ui.selectable_value(&mut chosen, object.number, object.name.as_str());
                }
            });
            menu.response.accessible_name("Object whose track it is");
        });
        if chosen != object.number {
            self.about = Some(chosen);
        }
    }
}

/// A whole number to drag or type. Returns whether a change of it has ended.
fn number(ui: &mut Ui, value: &mut usize, name: &str) -> bool {
    let field = DragValue::new(value)
        .range(COUNTS)
        .speed(0.1)
        .update_while_editing(false);
    let field = ui.add(field);
    let is_done = field.drag_stopped() || (field.changed() && !field.dragged());
    field.accessible_name(name);
    is_done
}

/// The controls for one object. Returns whether a change is complete, so that what comes
/// next is a step of its own.
fn controls(ui: &mut Ui, choice: &mut Choice) -> bool {
    let before = *choice;
    let mut is_done = true;
    ui.label(RichText::new("Points to show").strong());
    let reach = &mut choice.reach;
    ui.radio_value(reach, Reach::Nothing, "Nothing");
    ui.radio_value(reach, Reach::Now, "Only the current point");
    ui.horizontal(|ui| {
        let last = choice.last;
        ui.radio_value(reach, Reach::Last, "The last points:");
        is_done &= number(ui, &mut choice.last, "How many points") || last == choice.last;
        if last != choice.last {
            *reach = Reach::Last;
        }
    });
    ui.radio_value(reach, Reach::UpToNow, "All points up to now");
    ui.radio_value(reach, Reach::Whole, "The whole track");
    ui.checkbox(&mut choice.is_joined, "Join the points by a line")
        .on_hover_text("It is broken where the object was looked for and not found.");
    ui.add_space(4.0);
    ui.label(RichText::new("Labels beside the points").strong());
    ui.horizontal_wrapped(|ui| {
        for (label, name) in [
            (Label::None, "No labels"),
            (Label::Name, "Name"),
            (Label::Frame, "Frame number"),
            (Label::Time, "Time"),
        ] {
            let button = Button::selectable(choice.label == label, name).frame_when_inactive(true);
            if ui.add(button).clicked() {
                choice.label = label;
            }
        }
    });
    // The current point alone always has one.
    let has_every = choice.label != Label::None && choice.reach != Reach::Now;
    ui.add_enabled_ui(has_every, |ui| {
        ui.horizontal_wrapped(|ui| {
            let every = choice.every;
            ui.label("One label every");
            is_done &= number(ui, &mut choice.every, "Points from label to label")
                || every == choice.every;
            ui.label(if choice.every == 1 { "point" } else { "points" });
        });
    });
    is_done && before != *choice
}

impl Plugin for Trails {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Trails and labels"
    }

    fn about(&self) -> &'static str {
        "Choose which points of each object you see on the video, and label them."
    }

    fn search(&self) -> &'static str {
        "trace tail history annotate hide show look number"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        model::why_not(session)
    }

    fn leave(&mut self, _session: &mut Session) {
        *self = Self::default();
    }

    fn hint(&self, _session: &Session) -> String {
        "Choose what to see of each track. It stays so when you are done.".into()
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        let labels = canvas.labels_beside(self.object(session).number);
        if canvas.is_active && self.labels != labels {
            self.labels = labels;
            // The panel says how many there are.
            canvas.painter().ctx().request_repaint();
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        let p = palette(ui);
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(p.on_alert));
        }
        let object = self.object(session);
        self.pick(ui, session, &object);
        let choices = Choices::of(session).unwrap_or_default();
        let own = choices.get(object.number);
        let before = own.unwrap_or(Choice::usual(object.number));
        let mut choice = before;
        // In sight before anything is chosen, however short the window is.
        if let Some(checks) = model::about_checks(session, object.place) {
            ui.label(RichText::new(checks).size(13.0).color(p.on_alert));
        }
        if object.is_hidden {
            let note = "This object is hidden. Show it in the list of objects to see its track.";
            ui.label(RichText::new(note).size(13.0));
        }
        let is_done = controls(ui, &mut choice);
        if let Some(note) = self.labels.and_then(model::about_labels) {
            ui.label(RichText::new(note).size(13.0));
        }
        if choice != before {
            self.problem = Choices::choose(session, choice).err();
        }
        if is_done || ui.input(|i| i.pointer.any_released()) {
            session.settle();
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let usual = ui.add_enabled(own.is_some(), Button::new("Usual look"));
            if is_meant(&usual) {
                self.problem = Choices::forget(session, object.number).err();
            }
            if session.has_several() && is_meant(&ui.button("Same for every object")) {
                self.problem = Choices::choose_for_all(session, choice).err();
            }
        });
        let film = match own {
            Some(_) => "A video that you save with the track looks the same.",
            None => "A video that you save has a line that grows from point to point.",
        };
        ui.label(RichText::new(film).size(13.0));
    }

    fn trails(&self, session: &Session) -> Vec<(u32, Trail)> {
        Choices::of(session).unwrap_or_default().trails()
    }
}
