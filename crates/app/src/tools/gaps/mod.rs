//! Gaps: which frames have no point, and estimates for the short ones.

mod estimate;
mod graph;
mod model;

use super::{Canvas, Plugin};
use crate::model::{Estimates, Session, told};
use crate::ui::is_meant;
use crate::ui::theme::{is_short, palette};
use eframe::egui::{Color32, RichText, Stroke, Ui};
use estimate::{Found, NOT_MEASURED, Place};
use model::{Filled, Gap, MOST_GAPS};
use std::cell::RefCell;

const NOT_USED: &str = "No speed, curve, average or count uses estimates. A saved table has them in \
     rows and columns of their own, which say what they are.";

const PASSED_OVER: &str = "Frames that you passed over while placing points by hand do not count.";

const LEFT: &str = "There are no points in these frames, and the points beside them were placed by \
     hand. If you can see the object there, go to the frame, press Done and add points. Gaps \
     between points placed by hand are not estimated.";

const RANGE: &str = "The ± is a 95 % range if the motion was smooth. It does not allow for a bounce \
     or a push in the gap.";

const HOLLOW: &str = "Hollow points are estimates, not measurements.";

const GUESS: &str = "Where the table says only a guess, the motion beside the gap leaves room for a \
     bounce or a push in it.";

/// What came of the gaps that the user has asked to fill.
#[derive(Debug, Default)]
pub struct Looked {
    /// The state of the project that this is from, and the object that it is of.
    of: Option<(u64, u32)>,
    found: Vec<(Gap, Result<Found, String>)>,
}

#[derive(Default)]
pub struct Gaps {
    /// Kept, as the video is drawn many times a second.
    looked: RefCell<Looked>,
    /// The gap that could not be filled just now, and why. It holds for this revision of
    /// the project only, as places can be checked or moved since.
    refused: Option<(Gap, (u64, u32), String)>,
}

/// Changes whenever the gaps can have.
fn state(session: &Session) -> (u64, u32) {
    (session.revision(), session.chosen_object().number)
}

/// Every estimate on show. None of them is a measurement.
fn estimates(looked: &Looked) -> impl Iterator<Item = &Place> {
    let found = looked
        .found
        .iter()
        .filter_map(|(_, found)| found.as_ref().ok());
    found.flat_map(|found| &found.places)
}

impl Gaps {
    fn look(&self, session: &Session) {
        let now = Some(state(session));
        let mut looked = self.looked.borrow_mut();
        if looked.of != now {
            *looked = Looked {
                of: now,
                found: model::found(session),
            };
        }
    }

    fn row(&mut self, ui: &mut Ui, session: &mut Session, gap: &Gap) {
        let name = gap.name();
        ui.label(RichText::new(&name).strong());
        let looked = self.looked.borrow();
        let found = looked.found.iter().find(|(of, _)| of == gap);
        let found = found.map(|(_, found)| found.clone());
        drop(looked);
        ui.horizontal_wrapped(|ui| {
            if ui.button(format!("Go to frame {}", gap.first)).clicked() {
                session.pause();
                session.show(gap.first);
            }
            let small = name.to_lowercase();
            let (words, change): (_, fn(&mut Session, &Gap) -> _) = match found {
                Some(_) => (format!("Remove estimates for {small}"), model::empty),
                None => (format!("Estimate {small}"), model::fill),
            };
            if is_meant(&ui.button(words)) {
                let refused = change(session, gap).err();
                self.refused = refused.map(|why| (*gap, state(session), why));
            }
        });
        let now = (*gap, state(session));
        let refused = self.refused.iter().find(|(of, at, _)| (*of, *at) == now);
        if let Some((.., why)) = refused {
            warn(ui, why);
        }
        match &found {
            Some(Ok(found)) => estimated(ui, session, found),
            Some(Err(why)) => warn(ui, why),
            None => {}
        }
        ui.add_space(8.0);
    }

    fn graph(&self, ui: &mut Ui, session: &Session, gaps: &[Gap], height: f32) {
        let looked = self.looked.borrow();
        graph::show(ui, session, gaps, &looked, height);
        if estimates(&looked).next().is_some() {
            ui.label(HOLLOW);
        }
    }
}

fn warn(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(palette(ui).on_alert));
}

/// The holes between points placed by hand, with a way to each.
fn left_by_hand(ui: &mut Ui, session: &mut Session, all: &[(usize, usize)]) {
    ui.label(LEFT);
    for (first, last) in all.iter().take(MOST_GAPS) {
        let name = match first == last {
            true => format!("Frame {first}"),
            false => format!("Frames {first} to {last}"),
        };
        ui.label(RichText::new(name).strong());
        if ui.button(format!("Go to frame {first}")).clicked() {
            session.pause();
            session.show(*first);
        }
    }
    ui.add_space(8.0);
}

fn estimated(ui: &mut Ui, session: &Session, found: &Found) {
    if found.is_doubtful {
        warn(ui, &found.warning);
    } else {
        ui.label(&found.warning);
    }
    for place in &found.places {
        ui.label(RichText::new(reading(session, place)).small());
    }
}

/// Such as `Frame 20, estimated: x = 0.512 m ± 0.004 m, y = …`.
fn reading(session: &Session, Place { at, .. }: &Place) -> String {
    let unit = &session.analysis().unit;
    let (x, y) = (told(at.x, unit), told(at.y, unit));
    format!("Frame {}, estimated: x = {x}, y = {y}", at.frame)
}

impl Plugin for Gaps {
    fn key(&self) -> &'static str {
        model::KEY
    }

    fn name(&self) -> &'static str {
        "Gaps between points"
    }

    fn about(&self) -> &'static str {
        "See which frames have no point, and estimate short gaps."
    }

    fn search(&self) -> &'static str {
        "missing fill interpolate autofill hole lost skipped"
    }

    fn why_not(&self, session: &Session) -> Option<String> {
        if let Some(why) = session.needs_still_camera() {
            return Some(why);
        }
        if session.object().marks.is_empty() {
            return Some("Follow the object or mark it by hand first.".into());
        }
        let problem = session.problem().map(str::to_owned);
        problem.or_else(|| Filled::of(session).err())
    }

    fn leave(&mut self, _session: &mut Session) {
        self.refused = None;
    }

    fn hint(&self, _session: &Session) -> String {
        "Nothing is filled until you ask for it.".into()
    }

    /// Hollow, while measured points are full.
    fn paint(&mut self, canvas: &Canvas<'_>, session: &mut Session) {
        self.look(session);
        let painter = canvas.painter();
        let width = if canvas.is_active { 2.0 } else { 1.2 };
        for Place { pixel, at } in estimates(&self.looked.borrow()) {
            let middle = canvas.to_screen(*pixel);
            let is_shown = canvas.frame == Some(at.frame);
            let radius = if is_shown { 7.0 } else { 3.6 };
            let edge = Stroke::new(width + 2.0, Color32::from_black_alpha(170));
            painter.circle_stroke(middle, radius, edge);
            painter.circle_stroke(middle, radius, Stroke::new(width, Color32::WHITE));
            if is_shown {
                let words = if at.is_guess {
                    "Only a guess"
                } else {
                    "Estimate"
                };
                canvas.label(*pixel, words);
            }
        }
    }

    fn has_panel(&self) -> bool {
        true
    }

    fn panel(&mut self, ui: &mut Ui, session: &mut Session) {
        self.look(session);
        let gaps = model::gaps(session);
        let passed_over = model::passed_over(session);
        if gaps.is_empty() && !passed_over.is_empty() {
            left_by_hand(ui, session, &passed_over);
            return;
        }
        if gaps.is_empty() {
            ui.label("No points are missing between the first one and the last.");
            if session.analysis().rows.iter().any(|row| row.by_hand) {
                ui.label(PASSED_OVER);
            }
            return;
        }
        // In a small window the list comes first.
        let is_low = is_short(ui);
        if !is_low {
            self.graph(ui, session, &gaps, 220.0);
        }
        for gap in gaps.iter().take(MOST_GAPS) {
            self.row(ui, session, gap);
        }
        // A click may have changed what there is to draw.
        self.look(session);
        if gaps.len() > MOST_GAPS {
            ui.label(format!(
                "Only the first {MOST_GAPS} of {} gaps are listed.",
                gaps.len()
            ));
        }
        if !passed_over.is_empty() {
            left_by_hand(ui, session, &passed_over);
        }
        if is_low {
            self.graph(ui, session, &gaps, 140.0);
        }
        ui.label(NOT_USED);
        if estimates(&self.looked.borrow()).next().is_some() {
            ui.label(RANGE);
            let not_covered = &session.analysis().not_covered;
            if !not_covered.is_empty() {
                ui.label(not_covered);
            }
        }
    }

    fn estimates(&self, session: &Session) -> Option<Estimates> {
        self.look(session);
        let looked = self.looked.borrow();
        let points: Vec<_> = estimates(&looked).map(|place| place.at).collect();
        let has_guess = points.iter().any(|point| point.is_guess);
        let guess = if has_guess {
            format!(" {GUESS}")
        } else {
            String::new()
        };
        (!points.is_empty()).then(|| Estimates {
            points,
            note: format!("Gaps between points: {NOT_MEASURED} {RANGE}{guess}"),
        })
    }
}

#[cfg(test)]
mod tests;
