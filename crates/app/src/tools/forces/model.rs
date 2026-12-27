//! What the force diagram saves, and every way to change it.

use super::steps;
use crate::model::Session;
use serde::{Deserialize, Serialize};
use tracker_core::geom::Point;

pub const KEY: &str = "forces";

/// More would hide the picture, or be more than anybody drew.
const MOST: usize = 60;

const LONGEST_NAME: usize = 30;
const LONGEST_UNIT: usize = 12;

/// What a size may be, in its unit.
pub const SIZES: std::ops::RangeInclusive<f64> = 1e-9..=1e9;

pub const OUT_OF_RANGE: &str =
    "At this scale that size is out of range. Change the length of the arrows first.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Force {
    /// Kept when another is deleted, as the colour goes with it.
    pub number: u32,
    pub name: String,
    pub unit: String,
    pub size: f64,
    /// What stands after ± for the size, if anything was typed.
    pub half: Option<f64>,
    /// Which way it points on the plane that is measured, in degrees from 0 to 360 as they
    /// would be if the axes had not been turned. So turning the axes changes the direction
    /// that is told, and not where the arrow points in the picture.
    pub turn: f64,
    /// The only frame that it is in, or nothing if it is in the whole clip.
    pub frame: Option<usize>,
}

/// Where the forces start in one frame, or in every frame that has no place of its own.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    pub frame: Option<usize>,
    pub at: Point,
}

/// Every yes or no here is no by default, so that nothing is saved until something changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Diagram {
    /// In the order of their numbers, which is also that of tip to tail.
    pub all: Vec<Force>,
    /// One for the whole clip and for each frame that has forces of its own, in that order.
    pub starts: Vec<Start>,
    pub tip_to_tail: bool,
    pub hides_sum: bool,
    /// Whether nothing is drawn while the tool is not in use.
    pub goes_away: bool,
    /// How long 1 of the unit is drawn, in pixels of the video at the start.
    pub length: Option<f64>,
}

impl Force {
    /// The direction from the x axis of the project.
    pub fn direction(&self, session: &Session) -> f64 {
        tidy(self.turn - session.project().calibration.angle.to_degrees())
    }

    fn makes_sense(&self, last_frame: usize) -> bool {
        let is_half_right = |half: f64| half > 0.0 && half <= *SIZES.end();
        SIZES.contains(&self.size)
            && self.half.is_none_or(is_half_right)
            && (0.0..360.0).contains(&self.turn)
            && self.frame.is_none_or(|frame| frame <= last_frame)
            && check_name(&self.name).is_ok_and(|name| name == self.name)
            && check_unit(&self.unit).is_ok_and(|unit| unit == self.unit)
    }
}

/// From 0 to 360, without the last digits that turning there and back leaves.
fn tidy(degrees: f64) -> f64 {
    let rounded = (degrees.rem_euclid(360.0) * 1e8).round() / 1e8;
    if rounded >= 360.0 { 0.0 } else { rounded }
}

/// The turn that is saved for a direction from the x axis of the project.
pub fn turn(session: &Session, direction: f64) -> f64 {
    let turn = direction + session.project().calibration.angle.to_degrees();
    let turn = turn.rem_euclid(360.0);
    // A hair under 0 comes out as 360.
    if turn >= 360.0 { 0.0 } else { turn }
}

fn is_plain(text: &str, most: usize) -> bool {
    text.chars().count() <= most && !text.chars().any(char::is_control)
}

pub fn check_name(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Type a name, such as Weight.".into());
    }
    match is_plain(text, LONGEST_NAME) {
        true => Ok(text.into()),
        false => Err(format!(
            "Type a shorter name, of at most {LONGEST_NAME} letters."
        )),
    }
}

pub fn check_unit(text: &str) -> Result<String, String> {
    let text = text.trim();
    // "5 3" would be read as one number by whoever reads the panel.
    let is_number = text.starts_with(|c: char| c.is_ascii_digit() || "±+-.,".contains(c));
    match is_plain(text, LONGEST_UNIT) && !text.is_empty() && !is_number {
        true => Ok(text.into()),
        false => Err("Type a unit, such as N.".into()),
    }
}

impl Diagram {
    pub fn of(session: &Session) -> Result<Self, String> {
        let diagram: Self = session.part(KEY)?;
        if diagram.makes_sense(session) {
            Ok(diagram)
        } else {
            Err("The forces in this project make no sense, so they are not shown.".into())
        }
    }

    fn makes_sense(&self, session: &Session) -> bool {
        let last = session.clip.last();
        let mut before = 0;
        let is_in_order = self.all.iter().all(|force| {
            let is_next = force.number > before;
            before = force.number;
            is_next && force.makes_sense(last)
        });
        let places = self.starts.iter().map(|start| start.frame);
        self.all.len() <= MOST
            && is_in_order
            && places.eq(self.frames())
            && self
                .starts
                .iter()
                .all(|s| on_picture(session, s.at) == s.at)
            && self
                .length
                .is_none_or(|length| steps::RANGE.contains(&length))
    }

    /// `None` for the whole clip and every frame with forces of its own.
    fn frames(&self) -> Vec<Option<usize>> {
        let mut frames: Vec<_> = self.all.iter().map(|force| force.frame).collect();
        frames.sort_unstable();
        frames.dedup();
        frames
    }

    /// Change it as one step to undo. Nothing changes if `change` refuses.
    pub fn edit(
        session: &mut Session,
        label: &'static str,
        change: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut diagram = Self::of(session)?;
        change(&mut diagram)?;
        session.set_part(KEY, label, &diagram)
    }

    /// While something is dragged. Call [`Session::settle`] after it.
    pub fn adjust(
        session: &mut Session,
        label: &'static str,
        change: impl FnOnce(&mut Self),
    ) -> Result<(), String> {
        let mut diagram = Self::of(session)?;
        change(&mut diagram);
        session.adjust_part(KEY, label, &diagram)
    }

    /// Those that a frame shows.
    pub fn in_frame(&self, frame: usize) -> impl Iterator<Item = &Force> {
        let is_here = move |force: &&Force| force.frame.is_none_or(|own| own == frame);
        self.all.iter().filter(is_here)
    }

    /// The start of what a frame shows: its own, or else that of the whole clip.
    fn start(&self, frame: usize) -> Option<&Start> {
        let own = self.starts.iter().find(|start| start.frame == Some(frame));
        own.or_else(|| self.starts.iter().find(|start| start.frame.is_none()))
    }

    pub fn start_at(&self, frame: usize) -> Option<Point> {
        self.start(frame).map(|start| start.at)
    }

    pub fn move_start(&mut self, session: &Session, frame: usize, to: Point) {
        let of = self.start(frame).map(|start| start.frame);
        for start in &mut self.starts {
            if Some(start.frame) == of {
                start.at = on_picture(session, to);
            }
        }
    }

    pub fn get(&mut self, number: u32) -> Option<&mut Force> {
        self.all.iter_mut().find(|force| force.number == number)
    }

    /// Put one more into this frame or the whole clip. It starts where the others of the
    /// frame do, or at `start` if there are none.
    pub fn add(
        &mut self,
        session: &Session,
        frame: usize,
        is_only_here: bool,
        start: Point,
        (size, turn): (f64, f64),
    ) -> Result<(), String> {
        if !SIZES.contains(&size) {
            return Err(OUT_OF_RANGE.into());
        }
        let last = self.all.last().map_or(0, |force| force.number);
        let number = last.checked_add(1).filter(|_| self.all.len() < MOST);
        let number = number.ok_or("There is no room for more forces. Delete one first.")?;
        let before = self.in_frame(frame).last();
        let unit = before.map_or("N".into(), |force| force.unit.clone());
        let at = self.start_at(frame).unwrap_or(on_picture(session, start));
        self.all.push(Force {
            number,
            name: format!("Force {number}"),
            unit,
            size,
            half: None,
            turn,
            frame: is_only_here.then_some(frame),
        });
        self.keep_starts(at);
        Ok(())
    }

    pub fn delete(&mut self, number: u32) {
        self.all.retain(|force| force.number != number);
        self.keep_starts(Point::default());
    }

    /// Keep a force for this frame only, or put it into the whole clip.
    pub fn keep_to(&mut self, number: u32, frame: usize, is_only_here: bool) {
        let at = self.start_at(frame).unwrap_or_default();
        if let Some(force) = self.get(number) {
            force.frame = is_only_here.then_some(frame);
        }
        self.keep_starts(at);
    }

    /// One start for each that needs one. A new one is where the forces were seen to start.
    fn keep_starts(&mut self, at: Point) {
        let frames = self.frames().into_iter();
        let start = |frame| {
            let known = self.starts.iter().find(|start| start.frame == frame);
            known.copied().unwrap_or(Start { frame, at })
        };
        self.starts = frames.map(start).collect();
    }

    pub fn length(&self, session: &Session) -> f64 {
        self.length.unwrap_or_else(|| {
            let side = session.clip.width.min(session.clip.height) as f64;
            steps::round(side / 24.0)
        })
    }
}

/// A place at the very edge of the screen's picture can be a hair outside.
pub fn on_picture(session: &Session, at: Point) -> Point {
    let (w, h) = (session.clip.width as f64, session.clip.height as f64);
    Point::new(at.x.clamp(0.0, w), at.y.clamp(0.0, h))
}
