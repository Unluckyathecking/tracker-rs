//! Spectrum: a line across a picture of one, with wavelengths from lines of light that are
//! known.

mod graph;
mod model;
mod panel;
mod read;
mod table;

use super::{Canvas, Plugin, Touch};
use crate::model::Session;
use crate::ui::Looker;
use eframe::egui::{Color32, Ui};
use model::{KEY, Spectrum, Spot, Strip};
use read::{Seen, Which};
use std::sync::Arc;
use tracker_core::geom::{Measured, Point};

/// How near a click has to be to a peak or to the line, in points on the screen.
const NEAR: f64 = 12.0;

/// Room for a wavelength on the picture, in points on the screen.
const NAME: (f32, f32) = (36.0, 20.0);

#[derive(Default)]
pub struct SpectrumTool {
    /// One end, while the other is being chosen.
    first: Option<Point>,
    /// What is still being dragged out.
    draft: Option<(Point, Point)>,
    /// A place whose wavelength is being asked for.
    spot: Option<Spot>,
    /// It has just been marked, so the box should have the keyboard.
    is_new: bool,
    typed: String,
    /// The lamp to choose lines of.
    lamp: Option<&'static str>,
    /// Why the last change was not made.
    problem: Option<String>,
    looker: Looker<Which, Arc<Seen>>,
    /// The frame on show could not be read from the clip.
    is_blank: bool,
    /// The wavelength where the pointer is, for light that makes no peak.
    at_cross: Option<String>,
    /// Points on the screen for a pixel of the video, as it was last drawn.
    scale: Option<f64>,
}

impl SpectrumTool {
    /// Ask for the wavelength of this place.
    fn begin(&mut self, spot: Option<Spot>) {
        self.problem = None;
        self.spot = spot;
        self.is_new = spot.is_some();
        self.typed.clear();
    }

    /// Pixels of the video that are near for a hand.
    fn near(&self) -> f64 {
        NEAR / self.scale.unwrap_or(1.0).max(1e-6)
    }

    /// Whether this place counts as on the line.
    fn is_on(&self, line: &Strip, at: Point) -> bool {
        let (along, beside) = line.reach(at);
        let length = line.from.distance(line.to);
        (0.0..=length).contains(&along) && beside.abs() <= 0.5 * line.width + self.near()
    }

    /// Mark a line of light by hand. A peak near the place is meant, as it is placed better
    /// than any hand can.
    fn mark(&mut self, session: &Session, frame: usize, part: &Spectrum, line: &Strip, at: Point) {
        if !self.is_on(line, at) {
            self.problem = Some(
                "Click on the line to mark a line of light. To move the line, drag its ends."
                    .into(),
            );
            return;
        }
        let along = line.reach(at).0;
        let seen = self.looker.last().and_then(|(which, seen)| {
            let is_now = which.frame == frame && which.part == *part;
            Some((which, seen.as_ref().ok().filter(|_| is_now)?))
        });
        let of_peak = seen.and_then(|(which, seen)| {
            let peak = seen.peak_at(along, self.near())?;
            seen.spot(which, peak)
        });
        let (sin, cos) = line.angle().sin_cos();
        let by_hand = Spot {
            at: line.from + Point::new(cos, sin) * along,
            angle: line.angle(),
            error: session.project().calibration.click_error(),
            frame,
            width: line.width,
            is_clipped: false,
        };
        let spot = of_peak.unwrap_or(by_hand);
        if let Some(known) = part.known_at(&spot) {
            self.spot = None;
            self.problem = Some(format!(
                "This is {} already. Delete that mark first to change it.",
                part.known[known].name()
            ));
            return;
        }
        self.begin(Some(spot));
    }

    fn draw(&mut self, session: &mut Session, from: Point, to: Point) {
        self.problem = Spectrum::draw(session, from, to).err();
        self.spot = None;
    }

    fn line(&mut self, canvas: &Canvas<'_>, session: &mut Session, part: &Spectrum, line: Strip) {
        canvas.line(line.from, line.to);
        if !canvas.is_active {
            return;
        }
        canvas.band(&line.line());
        if let Some((which, Ok(seen))) = self.looker.last()
            && canvas.frame == Some(which.frame)
            && which.part.line == Some(line)
        {
            for peak in seen.pixels() {
                canvas.tick(&line.line(), peak, Color32::WHITE);
            }
        }
        let across = |spot: &Spot| {
            let (sin, cos) = line.angle().sin_cos();
            Some(line.from + Point::new(cos, sin) * spot.place(&line)?.value)
        };
        // In a small window names would hide each other. All of them are in the panel.
        let mut named: Vec<Point> = Vec::new();
        for known in &part.known {
            if let Some(at) = across(&known.spot) {
                canvas.tick(&line.line(), at, canvas.colour());
                let is_free = |other: &Point| {
                    let by = canvas.to_screen(at) - canvas.to_screen(*other);
                    by.x.abs() > NAME.0 || by.y.abs() > NAME.1
                };
                if named.iter().all(is_free) {
                    canvas.label(at, &format!("{:.0}", known.wavelength));
                    named.push(at);
                }
            }
        }
        if let Some(at) = self.spot.as_ref().and_then(across) {
            canvas.tick(&line.line(), at, canvas.colour());
            canvas.label(at, "?");
        }
        let ends = [("First end", line.from), ("Second end", line.to)];
        let grips = ends.map(|(end, at)| canvas.handle(&format!("{end} of the line"), at));
        if grips.iter().any(|grip| grip.to.is_some()) {
            let [from, to] = [0, 1].map(|k| grips[k].to.unwrap_or(ends[k].1));
            self.problem = Spectrum::move_line(session, Strip { from, to, ..line }).err();
        }
        if grips.iter().any(|grip| grip.is_let_go) {
            session.settle();
        }
        let at_cross = self.read_at_cross(canvas, session, part, &line);
        if at_cross != self.at_cross {
            // It is told above the video, which has been drawn already.
            self.at_cross = at_cross;
            canvas.painter().ctx().request_repaint();
        }
    }

    fn read_at_cross(
        &self,
        canvas: &Canvas<'_>,
        session: &Session,
        part: &Spectrum,
        line: &Strip,
    ) -> Option<String> {
        let at = canvas.aim.filter(|at| self.is_on(line, *at))?;
        let (which, seen) = self.looker.last()?;
        let seen = seen.as_ref().ok().filter(|_| which.part == *part)?;
        let error = session.project().calibration.click_error();
        let place = Measured::new(line.reach(at).0, error);
        Some(read::say(&seen.scaled()?.at(place)?))
    }

    /// Look at the line in the picture on show.
    fn look(&mut self, canvas: &Canvas<'_>, session: &Session, part: Spectrum) {
        self.is_blank = canvas.is_blank();
        if self.is_blank || part.line.is_none() {
            self.looker.forget();
            return;
        }
        if let (Some(frame), Some(image)) = (canvas.frame, canvas.picture()) {
            let ctx = canvas.painter().ctx().clone();
            let encoding = model::encoding(session);
            self.looker.want(&ctx, Which { frame, part }, |which| {
                let which = which.clone();
                move || read::look(&image, encoding, &which).map(Arc::new)
            });
        }
    }
}

impl Plugin for SpectrumTool {
    fn key(&self) -> &'static str {
        KEY
    }

    fn name(&self) -> &'static str {
        "Spectrum"
    }

    fn about(&self) -> &'static str {
        "Read wavelengths off a picture of a spectrum, from lines that you know."
    }

    fn search(&self) -> &'static str {
        // Not "spectroscopy": "copy" is in it, and leads to the data table.
        "wavelength spectroscope spectrometer nanometres nm grating prism rainbow \
         emission absorption hydrogen helium mercury sodium neon cadmium"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        Spectrum::of(session).err()
    }

    fn leave(&mut self, _session: &mut Session) {
        self.first = None;
        self.draft = None;
        self.spot = None;
        self.at_cross = None;
        self.problem = None;
    }

    fn hint(&self, session: &Session) -> String {
        let part = Spectrum::of(session).unwrap_or_default();
        if part.line.is_none() {
            return match self.first {
                Some(_) => "Click the other end.",
                None => "Drag a line across the spectrum, from one end to the other.",
            }
            .into();
        }
        if self.spot.is_some() {
            return "Say which wavelength this line of light has.".into();
        }
        if let Some(at_cross) = &self.at_cross {
            return format!("At the cross: {at_cross}.");
        }
        match part.known.len() {
            0 => "Click a line of light whose wavelength you know.",
            1 => "Click another one that you know, far from the first.",
            _ => "Read the peaks, or click another line that you know.",
        }
        .into()
    }

    fn takes_touches(&self) -> bool {
        true
    }

    fn touch(&mut self, session: &mut Session, touch: Touch) {
        let part = Spectrum::of(session).unwrap_or_default();
        match touch {
            Touch::Click { frame, at } => {
                if let Some(line) = part.line {
                    self.first = None;
                    self.mark(session, frame, &part, &line, at);
                } else if let Some(from) = self.first.take() {
                    self.draw(session, from, at);
                } else {
                    self.first = Some(at);
                }
            }
            Touch::Drag { from, to, .. } => {
                self.first = None;
                self.draft = Some((from, to));
            }
            Touch::Drop { from, to, .. } => {
                self.draft = None;
                self.draw(session, from, to);
            }
        }
    }

    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        self.scale = Some(f64::from(canvas.scale()));
        let part = Spectrum::of(session).unwrap_or_default();
        if let Some(line) = part.line {
            self.first = None;
            self.line(canvas, session, &part, line);
        } else {
            self.spot = None;
            self.at_cross = None;
        }
        if let Some((from, to)) = self.draft.or(self.first.zip(canvas.aim)) {
            canvas.line(from, to);
        }
        if canvas.is_active {
            // What was moved just now counts.
            let part = Spectrum::of(session).unwrap_or_default();
            self.look(canvas, session, part);
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        self.show(ui, session);
    }
}

#[cfg(test)]
mod tests;
