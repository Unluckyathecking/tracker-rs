//! What stands beside the video: what to draw, and what was read.

use super::fringes::{Seen, Spacing};
use super::model::{
    COLOURS, EXPOSURE, Item, MEANING, Marks, Patch, Shape, Strip, colour_name, widest,
};
use super::{Brightness, Draw, graph, must_wait, table};
use crate::model::{Session, told};
use crate::ui::theme::{is_short, is_small};
use crate::ui::{is_meant, main_button, say};
use eframe::egui::{ComboBox, DragValue, Grid, ProgressBar, RichText, Ui};
use std::cell::RefCell;
use tracker_core::light::{Channel, Reading};
use tracker_core::notation::{number, written};

/// A line at an angle to the fringes crosses them further apart than they are.
const ACROSS: &str = "Draw the line straight across the fringes. At an angle, the distance reads \
    too large: 1.5 % at 10°.";

/// Two slits have this: the pattern of one slit lies over their fringes.
const FADING: &str = "Where fringes get fainter to the sides, their peaks sit slightly nearer to \
    the bright middle, so the distance reads a little small.";

const COVERS: &str = "± allows for noise in the picture and for small errors in placing the \
    scale. It does not cover a wrong known length, a line at an angle, fading fringes, or \
    something nearer to the camera or further away.";

const COVERS_PIXELS: &str = "No scale is set, so distances are in pixels. ± allows for noise in \
    the picture. It does not cover a line at an angle or fading fringes.";

fn height(ui: &Ui) -> f32 {
    if is_small(ui) {
        110.0
    } else if is_short(ui) {
        130.0
    } else {
        210.0
    }
}

impl Brightness {
    pub(super) fn show(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Some(why) = &self.problem {
            say(ui, why, true);
        }
        self.choose_what_to_draw(ui);
        let marks = Marks::of(session).unwrap_or_default();
        let Some(item) = self.item(&marks) else {
            ui.label(match self.draw {
                Draw::Line => {
                    "A line shows the brightness along it in this picture, with its peaks: \
                     fringes, a spectrum or the edge of a shadow."
                }
                Draw::Region(_) => {
                    "A region shows its mean brightness in each frame: a lamp that flashes, or \
                     something that changes colour."
                }
            });
            say(ui, MEANING, false);
            return;
        };
        self.chosen = Some(item);
        self.choose_item(ui, &marks, item);
        match item {
            Item::Line(number) => {
                let line = marks.lines.iter().find(|line| line.number == number);
                if let Some(line) = line {
                    self.of_line(ui, session, *line, marks.colour);
                }
            }
            Item::Region(number) => {
                let region = marks.regions.iter().find(|region| region.number == number);
                if let Some(region) = region {
                    self.of_region(ui, session, &marks, region);
                }
            }
        }
        ui.add_space(8.0);
        if is_meant(&ui.button(format!("Delete {}", item.name()))) {
            self.problem = Marks::delete(session, item).err();
        }
    }

    fn choose_what_to_draw(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            // With these words the buttons need a second row there, which the graph has to give.
            if !is_small(ui) {
                ui.label("Draw a");
            }
            for (draw, name) in [
                (Draw::Line, "Line"),
                (Draw::Region(Shape::Rectangle), "Rectangle"),
                (Draw::Region(Shape::Ellipse), "Ellipse"),
            ] {
                if ui.selectable_value(&mut self.draw, draw, name).clicked() {
                    self.first = None;
                }
            }
        });
    }

    /// Which line or region the rest is about. One alone needs no choice.
    fn choose_item(&mut self, ui: &mut Ui, marks: &Marks, item: Item) {
        let items = marks.items();
        if items.len() < 2 {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for other in items {
                let is_this = other == item;
                if ui.selectable_label(is_this, other.name()).clicked() {
                    self.chosen = Some(other);
                }
            }
        });
    }

    fn colour(&mut self, ui: &mut Ui, session: &mut Session, colour: Channel) {
        let mut chosen = colour;
        ui.horizontal(|ui| {
            ui.label("Look at");
            let menu = ComboBox::from_id_salt("colour of brightness")
                .selected_text(colour_name(colour))
                .show_ui(ui, |ui| {
                    for colour in COLOURS {
                        ui.selectable_value(&mut chosen, colour, colour_name(colour));
                    }
                });
            menu.response.accessible_name("Colour to look at");
        });
        if chosen != colour {
            self.problem = Marks::look_at(session, chosen).err();
        }
    }

    fn of_line(&mut self, ui: &mut Ui, session: &mut Session, line: Strip, colour: Channel) {
        let name = line.item().name();
        match self.looker.of(line.number) {
            None if self.is_blank => {
                let why = "This frame of the video could not be read, so it has no brightness.";
                say(ui, why, true);
            }
            None => {
                ui.label("Reading the line…");
            }
            Some((_, Err(why))) => {
                say(ui, why, true);
            }
            Some((_, Ok(seen))) => {
                spacing(ui, seen);
                graph::along(ui, &name, seen, colour, height(ui));
                // The first says what brightness is, and stands below.
                for note in seen.profile.notes.iter().skip(1) {
                    say(ui, note, true);
                }
                for note in &seen.notes {
                    say(ui, note, false);
                }
                if let Some(doubt) = session.project().distance_doubt() {
                    say(ui, &doubt, true);
                }
            }
        }
        self.colour(ui, session, colour);
        self.width(ui, session, line);
        if let Some((_, Ok(seen))) = self.looker.of(line.number) {
            peaks(ui, seen);
            if ui.button("Copy numbers").clicked() {
                ui.ctx().copy_text(table::copy_line(seen));
            }
            say(ui, MEANING, false);
            if seen.spacing().is_some() {
                say(ui, ACROSS, false);
                say(ui, FADING, false);
                let has_scale = session.project().calibration.scale.is_some();
                say(ui, if has_scale { COVERS } else { COVERS_PIXELS }, false);
            }
        }
    }

    fn width(&mut self, ui: &mut Ui, session: &mut Session, line: Strip) {
        let mut width = line.width;
        let typed = RefCell::new(None);
        let field = ui
            .horizontal(|ui| {
                let label = ui.label("Average over");
                let field = DragValue::new(&mut width)
                    .range(1.0..=widest(session))
                    .speed(0.2)
                    .max_decimals(1)
                    .update_while_editing(false)
                    .custom_formatter(|width, places| {
                        written(&eframe::emath::format_with_decimals_in_range(width, places))
                    })
                    .custom_parser(|text| {
                        let read = number(text);
                        typed.replace(Some(read.clone().err()));
                        read.ok()
                    })
                    .suffix(" pixels across");
                ui.add(field).labelled_by(label.id)
            })
            .inner;
        if let Some(wrong) = typed.take() {
            self.problem = wrong;
        }
        let is_new = width != line.width;
        if is_new {
            self.problem = Marks::widen(session, line, width).err();
        }
        // A drag is one step to undo, however long it is.
        if field.drag_stopped() || (is_new && !field.dragged()) {
            session.settle();
        }
    }

    fn of_region(&mut self, ui: &mut Ui, session: &mut Session, marks: &Marks, region: &Patch) {
        let colour = marks.colour;
        let readings = self.readings.of(session, region);
        let frame = session.frame();
        let now = readings.binary_search_by_key(&frame, |(frame, _)| *frame);
        let now = now.ok().map(|at| readings[at].1);
        let text = match now {
            Some(reading) => written(&format!("{:.1}", reading.mean.of(colour))),
            None => "not read".into(),
        };
        main_number(ui, "Mean brightness in this frame", &text);
        self.reading(ui, session, marks);
        if !readings.is_empty() {
            let name = region.item().name();
            let clicked = graph::over_time(ui, session, &name, &readings, colour, height(ui));
            if let Some(frame) = clicked {
                session.pause();
                session.show(frame);
            }
            limits(ui, &readings);
        }
        self.colour(ui, session, colour);
        if !readings.is_empty() {
            if ui.button("Copy numbers").clicked() {
                ui.ctx().copy_text(table::copy_region(session, &readings));
            }
            let rows = "The table has this in the rows of your object's points. Without points, \
                        copy the numbers from here.";
            say(ui, rows, false);
        }
        say(ui, MEANING, false);
        say(ui, EXPOSURE, false);
    }

    /// How far reading has come, or the button that begins it.
    fn reading(&mut self, ui: &mut Ui, session: &mut Session, marks: &Marks) {
        if let Some(why) = &self.failed {
            say(ui, why, true);
        }
        if let Some((read, all)) = self.readings.progress() {
            let part = read as f32 / all.max(1) as f32;
            let text = format!("{read} of {all} frames");
            ui.add(ProgressBar::new(part).text(text));
            let hint = "What has been read is kept.";
            if ui.button("Stop reading").on_hover_text(hint).clicked() {
                self.readings.stop();
            }
        } else if self.due.is_some() && must_wait(session) {
            let why = "Reading waits, as another tool is still working on the clip.";
            say(ui, why, false);
        } else if self.due.is_some() {
            ui.label("Reading begins in a moment.");
        } else if !self.readings.is_whole(session, &marks.regions)
            && main_button(ui, "Read every frame").clicked()
        {
            // At once, or when another tool is done with the clip.
            self.failed = None;
            self.due = Some(0.0);
        }
    }
}

fn main_number(ui: &mut Ui, name: &str, number: &str) {
    ui.label(name);
    ui.label(RichText::new(number).size(20.0).strong());
}

fn spacing(ui: &mut Ui, seen: &Seen) {
    match seen.spacing() {
        Some(Spacing::Even { each, has_missing }) => {
            main_number(ui, "Distance between fringes", &told(each, &seen.unit));
            let count = seen.places().len();
            let missing = match has_missing {
                true => " Where one is missing between them, that is allowed for.",
                false => "",
            };
            say(ui, &format!("From {count} peaks.{missing}"), false);
        }
        Some(Spacing::Two(gap)) => {
            main_number(ui, "Distance between the 2 peaks", &told(gap, &seen.unit));
        }
        Some(Spacing::Uneven) => {
            ui.label("The peaks are not evenly spaced, so there is no one distance. See the list.");
        }
        None => {
            ui.label(match seen.places()[..] {
                [] => "No peak stands clear of the noise.",
                _ => "One peak stands clear of the noise.",
            });
        }
    }
}

fn peaks(ui: &mut Ui, seen: &Seen) {
    let places = seen.places();
    if places.is_empty() {
        return;
    }
    let gaps = seen.gaps();
    Grid::new("peaks along a line")
        .striped(true)
        .show(ui, |ui| {
            let headings = [
                "Peak".to_owned(),
                format!("Place ({})", seen.unit),
                format!("Gap ({})", seen.unit),
            ];
            for heading in headings {
                ui.label(RichText::new(heading).small().strong());
            }
            ui.end_row();
            for (k, place) in places.iter().enumerate() {
                ui.label(format!("{}", k + 1));
                ui.label(told(*place, ""));
                if let Some(gap) = k.checked_sub(1).and_then(|k| gaps.get(k)) {
                    ui.label(told(*gap, ""));
                }
                ui.end_row();
            }
        });
}

/// Where the camera could show no more light, or no less.
fn limits(ui: &mut Ui, readings: &[(usize, Reading)]) {
    let all = readings.len();
    let count = |is: fn(&Reading) -> bool| readings.iter().filter(|(_, r)| is(r)).count();
    let (white, black) = (count(|r| r.clipped > 0), count(|r| r.black > 0));
    if white > 0 {
        let text = format!(
            "Part of the region is overexposed in {white} of {all} frames, so it was really \
             brighter than shown. Film again with less exposure."
        );
        say(ui, &text, true);
    }
    if black > 0 {
        let text = format!(
            "Part of the region is black in {black} of {all} frames, where faint light does not \
             show."
        );
        say(ui, &text, true);
    }
}
