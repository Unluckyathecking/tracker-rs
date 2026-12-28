//! What stands beside the video: the known lines, the graph and the wavelengths of the peaks.

use super::model::{Known, Spectrum, read_wavelength};
use super::read::{self, Reading, Scaled, Seen, Which};
use super::{SpectrumTool, table};
use super::{graph, model};
use crate::model::{Session, told};
use crate::ui::{choose_colour, choose_width, is_meant, main_button_if, say};
use eframe::egui::{Button, ComboBox, Key, RichText, TextEdit, Ui};
use tracker_core::export;
use tracker_core::geom::Measured;
use tracker_core::light::{CAMERA_LIMIT, LAMP_LINES, LAMP_PAIRS, Line, MEANING, WavelengthScale};
use tracker_core::notation::{self, written};

/// Those that a school is most likely to have come first. Their wavelengths, with the source,
/// are in the core's `light::lamps`: the NIST Handbook of Basic Atomic Spectroscopic Data by
/// Sansonetti and Martin.
const LAMPS: [&str; 6] = ["Hydrogen", "Helium", "Mercury", "Sodium", "Neon", "Cadmium"];

const COVERS: &str = "± allows for how exactly the known lines and the peak were placed, and for \
    how unevenly a grating or a prism may spread the light between them. It does not cover a \
    line of light that was taken for another one, or two lines seen as one.";

/// The lines of a lamp, and those that a simple spectroscope shows as one. Where the light is
/// `wide` nanometres wide, two that are closer together can only be seen as one.
pub(super) fn lines_of(lamp: &str, wide: Option<f64>) -> Vec<(Measured, &'static str)> {
    let is_hidden = |nm: f64| {
        LAMP_PAIRS.iter().any(|pair| {
            // Its lines are three times its uncertainty from its middle.
            let half = 3.0 * pair.wavelength.sigma;
            let is_of_it = (nm - pair.wavelength.value).abs() < half + 0.005;
            pair.element == lamp && is_of_it && wide.is_some_and(|wide| wide > 2.0 * half)
        })
    };
    let lines = LAMP_LINES.iter().filter(|line| line.element == lamp);
    let lines = lines.filter(|line| !is_hidden(line.wavelength));
    let lines = lines.map(|line| (Measured::new(line.wavelength, 0.0), ""));
    let pairs = LAMP_PAIRS.iter().filter(|pair| pair.element == lamp);
    let pairs = pairs.map(|pair| (pair.wavelength, ", 2 seen as 1"));
    let mut all: Vec<_> = lines.chain(pairs).collect();
    all.sort_by(|a, b| a.0.value.total_cmp(&b.0.value));
    all
}

/// Roughly, to find the line by.
fn colour_word(wavelength: f64) -> &'static str {
    match wavelength {
        w if w < 450.0 => "violet",
        w if w < 485.0 => "blue",
        w if w < 500.0 => "blue-green",
        w if w < 565.0 => "green",
        w if w < 592.0 => "yellow",
        w if w < 625.0 => "orange",
        _ => "red",
    }
}

fn is_same(wavelength: f64, known: &Known) -> bool {
    (known.wavelength - wavelength).abs() < 0.005
}

impl SpectrumTool {
    pub(super) fn show(&mut self, ui: &mut Ui, session: &mut Session) {
        if let Some(why) = &self.problem {
            say(ui, why, true);
        }
        let part = Spectrum::of(session).unwrap_or_default();
        let Some(line) = part.line else {
            ui.label(
                "Draw a line across the spectrum of a lamp. Then say which wavelength two or more \
                 of its lines of light have, and you can read all the others.",
            );
            say(ui, CAMERA_LIMIT, false);
            return;
        };
        self.ask_wavelength(ui, session, &part);
        // Taken out, as what is chosen below changes the rest of the tool.
        let last = self.looker.last().cloned();
        let last = last.filter(|(which, _)| which.part.line.is_some());
        match &last {
            None if self.is_blank => {
                let why = "This frame of the video could not be read, so it has no spectrum.";
                say(ui, why, true);
            }
            None => {
                ui.label("Reading the line…");
            }
            Some((_, Err(why))) => {
                say(ui, why, true);
            }
            Some((which, Ok(seen))) => self.what_is_seen(ui, session, which, seen),
        }
        self.known(
            ui,
            session,
            &part,
            last.as_ref().and_then(|(which, seen)| {
                let is_now = which.part == part;
                seen.as_ref().ok().filter(|_| is_now)?.scaled()
            }),
        );
        if let Some(colour) = choose_colour(ui, "colour of a spectrum", part.colour) {
            self.problem = Spectrum::look_at(session, colour).err();
        }
        let widest = Line::widest(model::picture(session));
        let (width, is_done) = choose_width(ui, line.width, widest);
        match width {
            Err(why) => self.problem = Some(why),
            Ok(None) => {}
            Ok(Some(width)) => {
                let line = model::Strip { width, ..line };
                self.problem = Spectrum::move_line(session, line).err();
            }
        }
        if is_done {
            session.settle();
        }
        if let Some((which, Ok(seen))) = &last {
            take_away(ui, session, which, seen);
            if seen.scaled().is_some() {
                say(ui, COVERS, false);
            }
        }
        say(ui, MEANING, false);
        say(ui, CAMERA_LIMIT, false);
        ui.add_space(8.0);
        if is_meant(&ui.button("Delete the line")) {
            self.problem = Spectrum::delete_line(session).err();
            self.spot = None;
        }
    }

    /// Which wavelength the place that was marked last has.
    fn ask_wavelength(&mut self, ui: &mut Ui, session: &mut Session, part: &Spectrum) {
        let Some(spot) = self.spot else {
            return;
        };
        ui.label(RichText::new("Which wavelength is this line of light?").strong());
        if spot.is_clipped {
            let why = "It is overexposed, so its place is unsure. Choose another if you can.";
            say(ui, why, true);
        }
        let wide = self.looker.last().and_then(|(which, seen)| {
            let place = spot.place(&which.part.line?)?.value;
            seen.as_ref().ok()?.nanometres_wide(place)
        });
        let mut chosen = None;
        ui.horizontal(|ui| {
            let label = ui.label("Type it:");
            let field = TextEdit::singleline(&mut self.typed)
                .hint_text(written("546.1"))
                .char_limit(20)
                .desired_width(80.0);
            let field = ui.add(field).labelled_by(label.id);
            if std::mem::take(&mut self.is_new) {
                field.request_focus();
            }
            ui.label("nm");
            let is_typed = !self.typed.trim().is_empty();
            let is_entered = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if main_button_if(ui, is_typed, "Set").clicked() || (is_entered && is_typed) {
                match read_wavelength(&self.typed) {
                    Ok(wavelength) => chosen = Some(wavelength),
                    Err(why) => self.problem = Some(why),
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Or a lamp:");
            let menu = ComboBox::from_id_salt("lamp of a spectrum")
                .selected_text(self.lamp.unwrap_or(LAMPS[0]))
                .show_ui(ui, |ui| {
                    for lamp in LAMPS {
                        let is_this = self.lamp.unwrap_or(LAMPS[0]) == lamp;
                        if ui.selectable_label(is_this, lamp).clicked() {
                            self.lamp = Some(lamp);
                        }
                    }
                });
            menu.response.accessible_name("Lamp");
        });
        ui.horizontal_wrapped(|ui| {
            for (wavelength, more) in lines_of(self.lamp.unwrap_or(LAMPS[0]), wide) {
                let nm = wavelength.value;
                let is_free = !part.known.iter().any(|known| is_same(nm, known));
                let name = written(&format!("{nm:.2} nm {}{more}", colour_word(nm)));
                if ui.add_enabled(is_free, Button::new(name)).clicked() {
                    chosen = Some(wavelength);
                }
            }
        });
        if ui.button("Cancel").clicked() {
            self.spot = None;
        }
        if let Some(wavelength) = chosen {
            let known = Known {
                spot,
                wavelength: wavelength.value,
                unsure: wavelength.sigma,
            };
            self.problem = Spectrum::add_known(session, known).err();
            if self.problem.is_none() {
                self.spot = None;
            }
        }
        ui.separator();
    }

    fn what_is_seen(&mut self, ui: &mut Ui, session: &Session, which: &Which, seen: &Seen) {
        if let Some(Err(why)) = &seen.scale {
            say(ui, why, true);
        }
        graph::show(ui, seen, which);
        self.peaks(ui, session, which, seen);
        for warning in seen.warnings(which) {
            say(ui, &warning, true);
        }
    }

    fn peaks(&mut self, ui: &mut Ui, session: &Session, which: &Which, seen: &Seen) {
        if seen.peaks.is_empty() {
            ui.label("No peak stands clear of the noise. Click on the line to mark a place on it.");
            return;
        }
        ui.label(RichText::new("Peaks").strong());
        let mut is_beyond = false;
        for (k, peak) in seen.peaks.iter().enumerate() {
            let reading = seen.reading(which, peak);
            let text = match reading {
                Reading::Known(known) => format!("{}, known", which.part.known[known].name()),
                Reading::At(there) => {
                    is_beyond |= there.beyond_marks;
                    read::say(&there)
                }
                Reading::None => format!("at {}", told(peak.distance, "px")),
            };
            let unsure = if peak.clipped { ", overexposed" } else { "" };
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{}: {text}{unsure}", k + 1));
                if !matches!(reading, Reading::Known(_)) {
                    let button = ui.button("Set");
                    let hint = "Say which wavelength this is, if you know it.";
                    let button = button.on_hover_text(hint);
                    if button.clicked() && session.is_settled() {
                        self.begin(seen.spot(which, peak));
                    }
                    button.accessible_name(format!("Set the wavelength of peak {}", k + 1));
                }
            });
        }
        if is_beyond {
            let why = "Beyond the outer known lines nothing checks the scale, so a wavelength \
                       there has no ±. Mark a known line further out.";
            say(ui, why, true);
        }
    }

    /// The known lines, and the scale through them.
    fn known(
        &mut self,
        ui: &mut Ui,
        session: &mut Session,
        part: &Spectrum,
        scaled: Option<&Scaled>,
    ) {
        ui.label(RichText::new("Known lines").strong());
        match part.known.len() {
            0 => {
                say(
                    ui,
                    "None yet. Click on a line of light, or press Set beside a peak.",
                    false,
                );
            }
            1 => {
                say(
                    ui,
                    "One more is needed for a scale. Two far apart are best.",
                    false,
                );
            }
            _ => {}
        }
        let off = scaled.filter(|scaled| scaled.miss().is_some());
        for (k, known) in part.known.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                let off = off.map(|scaled| scaled.off[k]);
                ui.label(match off {
                    Some(off) if off.abs() < 0.005 => {
                        written(&format!("{}: 0.00 nm off", known.name()))
                    }
                    Some(off) => {
                        let off = written(&format!("{off:+.2}")).replace('-', "−");
                        format!("{}: {off} nm off", known.name())
                    }
                    None => known.name(),
                });
                let button = ui.button("Delete");
                if is_meant(&button) {
                    self.problem = Spectrum::delete_known(session, known).err();
                }
                button.accessible_name(format!("Delete {}", known.name()));
            });
        }
        if let Some(miss) = off.and_then(Scaled::miss) {
            let text = format!(
                "The known lines are typically {miss:.2} nm off the scale. That has no ± of its \
                 own: the ± of the peaks allows for it."
            );
            say(ui, &written(&text), false);
        }
        if part.known.len() >= WavelengthScale::LEAST_TO_BEND {
            let mut may_bend = part.may_bend;
            let hint = "Gratings and prisms do not spread light quite evenly.";
            let field = ui.checkbox(&mut may_bend, "Let the scale bend slightly");
            if field.on_hover_text(hint).changed() {
                self.problem = Spectrum::let_bend(session, may_bend).err();
            }
            if let Some(bend) = scaled.and_then(Scaled::bend) {
                let text = format!("It bends by {} in the middle.", told(bend, "nm"));
                say(ui, &text, false);
            }
        }
    }
}

fn take_away(ui: &mut Ui, session: &mut Session, which: &Which, seen: &Seen) {
    ui.horizontal_wrapped(|ui| {
        let copy = ui.button("Copy numbers").clicked();
        let save = ui.button("Save as a table…").clicked();
        let Some(table) = (copy || save).then(|| table::table(seen, which)).flatten() else {
            return;
        };
        if copy {
            ui.ctx()
                .copy_text(export::clipboard(&table, notation::now().style.decimal));
        } else {
            session.save_tool_table("spectrum", table);
        }
    });
}
