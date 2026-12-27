//! What stands beside the video: what to draw, and all that can be changed.

use super::model::{self, Drawings, Kind};
use super::{Draft, DrawOnVideo, TypedFrames, paint};
use crate::model::Session;
use crate::ui::is_meant;
use crate::ui::theme::palette;
use eframe::egui::{
    Color32, Response, RichText, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo, vec2,
};
use tracker_core::drawing::{Colour, Drawing, LONGEST, When};

const ONLY: &str = "These are only drawings: nothing is measured from them. To measure, use the \
                    tools Tape measure and Protractor.";

impl DrawOnVideo {
    pub fn show_panel(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Some(why) = &self.problem {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        self.kinds(ui, session);
        self.new_words(ui, session);
        self.colours(ui, session);
        let drawings = Drawings::of(session).unwrap_or_default();
        // Undo may have taken it away.
        let chosen = self.chosen.and_then(|number| drawings.get(number));
        if let Some(drawing) = chosen {
            ui.add_space(4.0);
            self.change(ui, session, drawing);
        }
        ui.add_space(4.0);
        ui.label(RichText::new(ONLY).size(13.0));
        if drawings.all.is_empty() {
            return;
        }
        ui.add_space(4.0);
        ui.label(RichText::new("All drawings").strong());
        for drawing in &drawings.all {
            self.row(ui, session, drawing);
        }
        ui.label(RichText::new("A video that you save has them too.").size(13.0));
    }

    fn kinds(&mut self, ui: &mut Ui, session: &mut Session) {
        ui.horizontal_wrapped(|ui| {
            for kind in Kind::ALL {
                let button = ui.selectable_label(self.kind == kind, kind.name());
                if button.clicked() {
                    self.take_typed(session);
                    self.choose(None);
                    self.draft = Draft::Nothing;
                    self.kind = kind;
                    self.is_picked = true;
                }
            }
        });
    }

    /// The box for words that are not on the video yet.
    fn new_words(&mut self, ui: &mut Ui, session: &mut Session) {
        let Draft::Words { text, is_new, .. } = &mut self.draft else {
            return;
        };
        let field = words_box(ui, text, "New words");
        if std::mem::take(is_new) {
            field.request_focus();
            field.scroll_to_me(None);
        } else if field.lost_focus() {
            self.take_typed(session);
        }
    }

    fn colours(&mut self, ui: &mut Ui, session: &mut Session) {
        let drawings = Drawings::of(session).unwrap_or_default();
        let chosen = self.chosen.and_then(|number| drawings.get(number));
        let now = chosen.map_or(self.colour, |drawing| drawing.colour);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for colour in Colour::ALL {
                if swatch(ui, colour, colour == now).clicked() {
                    self.colour = colour;
                    if let Some(drawing) = chosen {
                        self.problem = Drawings::set_colour(session, drawing.number, colour).err();
                    }
                }
            }
        });
    }

    fn change(&mut self, ui: &mut Ui, session: &mut Session, drawing: &Drawing) {
        let (number, name) = (drawing.number, model::name(drawing));
        ui.label(RichText::new(&name).strong());
        if let Some(saved) = drawing.figure.words() {
            let typed = self.words.as_ref().map(|(_, text)| text.clone());
            let mut text = typed.unwrap_or_else(|| saved.to_owned());
            let field = words_box(ui, &mut text, "Words");
            if field.changed() {
                self.words = Some((number, text));
            }
            if field.lost_focus() {
                self.take_typed(session);
            }
        }
        self.when(ui, session, drawing);
        let when = drawing.when;
        let frame = session.frame();
        if let When::Frames { first, .. } = when
            && !when.has(frame)
        {
            ui.label(format!("It is not in frame {frame}, which is on show."));
            if ui.button(format!("Go to frame {first}")).clicked() {
                go_to(session, first);
            }
        }
        if is_meant(&ui.button(format!("Delete {name}"))) {
            self.delete(session, number);
        }
    }

    /// Which frames show it.
    fn when(&mut self, ui: &mut Ui, session: &mut Session, drawing: &Drawing) {
        let frame = session.frame();
        let only = match drawing.when {
            When::Frames { first, last } if first == last => Some(first),
            _ => None,
        };
        let is_whole = drawing.when == When::WholeClip;
        let mut wish = None;
        ui.label("Show it in:");
        if ui.radio(is_whole, "The whole clip").clicked() {
            wish = Some(When::WholeClip);
        }
        let name = only.map_or("Only this frame".into(), |only| {
            format!("Only frame {only}")
        });
        let is_only = ui.radio(only.is_some(), name).clicked();
        if is_only && only.is_none() {
            wish = Some(When::Frames {
                first: frame,
                last: frame,
            });
        }
        let is_part = !is_whole && only.is_none();
        let name = "From one frame to another";
        if ui.radio(is_part, name).clicked() && !is_part {
            wish = Some(model::some_frames(session));
        }
        if let When::Frames { first, last } = drawing.when
            && is_part
        {
            wish = wish.or(self.ends(ui, session, drawing.number, [first, last]));
        }
        if let Some(when) = wish.filter(|when| *when != drawing.when) {
            self.frames = None;
            self.problem = Drawings::set_when(session, drawing.number, when).err();
        }
    }

    /// Two boxes for the frames, and buttons that take the one on show.
    fn ends(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        number: u32,
        [first, last]: [usize; 2],
    ) -> Option<When> {
        let saved = [first, last].map(|frame| frame.to_string());
        let typed = self.frames.as_ref().map(|typed| typed.texts.clone());
        let mut texts = typed.unwrap_or(saved);
        let (mut has_changed, mut is_left) = (false, false);
        ui.horizontal_wrapped(|ui| {
            for (text, name) in texts.iter_mut().zip(["First frame", "Last frame"]) {
                let label = ui.label(name);
                let field = TextEdit::singleline(text)
                    .id_salt(("drawings", name))
                    .desired_width(44.0);
                let field = ui.add(field).labelled_by(label.id);
                has_changed |= field.changed();
                is_left |= field.lost_focus();
            }
        });
        if has_changed {
            self.frames = Some(TypedFrames {
                number,
                texts,
                refused: None,
            });
        }
        if is_left {
            self.take_typed(session);
        }
        let refused = self
            .frames
            .as_ref()
            .and_then(|typed| typed.refused.as_ref());
        if let Some(why) = refused {
            ui.label(RichText::new(why).color(palette(ui).on_alert));
        }
        let frame = session.frame();
        let mut wish = None;
        ui.horizontal_wrapped(|ui| {
            if ui.button("Begin at this frame").clicked() {
                wish = Some(When::Frames {
                    first: frame,
                    last: last.max(frame),
                });
            }
            if ui.button("End at this frame").clicked() {
                wish = Some(When::Frames {
                    first: first.min(frame),
                    last: frame,
                });
            }
        });
        wish
    }

    fn row(&mut self, ui: &mut Ui, session: &mut Session, drawing: &Drawing) {
        let is_chosen = self.chosen == Some(drawing.number);
        let words = drawing.figure.words();
        let words = words.map_or(String::new(), |words| format!(" “{words}”"));
        let (name, frames) = (model::name(drawing), model::frames(drawing.when));
        let text = format!("{name}{words}: {frames}");
        if ui.selectable_label(is_chosen, text).clicked() {
            self.take_typed(session);
            self.draft = Draft::Nothing;
            self.choose(Some(drawing.number));
            self.is_picked = false;
            if let When::Frames { first, .. } = drawing.when
                && !drawing.when.has(session.frame())
            {
                go_to(session, first);
            }
        }
    }
}

fn go_to(session: &mut Session, frame: usize) {
    session.pause();
    session.show(frame);
}

fn words_box(ui: &mut Ui, text: &mut String, name: &str) -> Response {
    let label = ui.label(name);
    let field = TextEdit::singleline(text)
        .id_salt(("drawings", name))
        .char_limit(LONGEST)
        .hint_text("e.g. ramp, 20°")
        .desired_width(f32::INFINITY);
    ui.add(field).labelled_by(label.id)
}

/// A button in one of the colours. The chosen one has a ring, and says so to a screen reader.
fn swatch(ui: &mut Ui, colour: Colour, is_chosen: bool) -> Response {
    let (room, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let name = colour.name();
    response
        .widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), is_chosen, name));
    let ink = palette(ui).ink;
    let inner = room.shrink(6.0);
    let painter = ui.painter();
    painter.rect_filled(inner, 3.0, paint::colour(colour));
    // White would not show on a white panel.
    painter.rect_stroke(
        inner,
        3.0,
        Stroke::new(1.0, Color32::BLACK),
        StrokeKind::Outside,
    );
    if is_chosen {
        painter.rect_stroke(
            room.shrink(1.0),
            5.0,
            Stroke::new(2.0, ink),
            StrokeKind::Inside,
        );
    }
    if response.has_focus() {
        let edge = Stroke::new(2.0, palette(ui).accent);
        painter.rect_stroke(room, 6.0, edge, StrokeKind::Outside);
    }
    response.on_hover_text(name)
}
