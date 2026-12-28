//! How many frames a step goes on, and going straight to a frame.
//!
//! The step size says which frames count, so it is part of the project and can be undone.
//! How fast the clip plays is only for looking, and is in no project.

use super::{End, Session};
use std::num::NonZeroUsize;
use tracker_core::notation::{self, Decimal, Time, Units};
use tracker_core::project::ClipRange;

const STEP: &str = "step size";

/// How the clip plays. It changes no number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    /// How many times as fast as the file.
    pub times: f64,
    /// Whether it begins again at the end.
    pub is_over_and_over: bool,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            times: 1.0,
            is_over_and_over: false,
        }
    }
}

/// How long it was played, and how much of that went by waiting for pictures. In seconds,
/// and what is long ago counts for little.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Lag {
    all: f64,
    lost: f64,
}

impl Lag {
    pub fn add(&mut self, seconds: f64, lost: f64) {
        self.all += seconds;
        self.lost += lost;
        if self.all > 2.0 {
            self.all *= 0.5;
            self.lost *= 0.5;
        }
    }

    fn is_long(self) -> bool {
        self.all > 0.5 && self.lost > 0.15 * self.all
    }
}

impl Session {
    /// Whether it plays slower than was chosen, as the pictures do not come fast enough.
    pub fn is_late(&self) -> bool {
        self.lag.is_long()
    }

    /// From one frame that counts to the next. The frames between are looked at while
    /// something is followed, but nothing is worked out from them.
    pub fn step_size(&self) -> usize {
        self.every_nth().get()
    }

    /// Use every nth frame. It joins the changes before it as one until
    /// [`Self::settle`].
    ///
    /// The first point still counts, as it is the one that was clicked, and time may count
    /// from it. So the part may begin a few frames later, where there are no points.
    pub fn set_step_size(&mut self, frames: usize) {
        if !self.is_settled() {
            return;
        }
        let before = self.every_nth();
        let last = self.clip.last();
        let step = NonZeroUsize::new(frames.min(last)).unwrap_or(NonZeroUsize::MIN);
        if step == before {
            return;
        }
        let (start, end) = self.used_part();
        // It was moved by a step size, and not by the user.
        let is_free = start < before.get() && self.first_mark(0).is_none_or(|mark| mark >= start);
        let start = if is_free { 0 } else { start };
        let first = self.first_mark(start).filter(|mark| *mark <= end);
        let start = first.map_or(start, |mark| start + (mark - start) % step.get());
        let is_all = step == NonZeroUsize::MIN && (start, end) == (0, last);
        let range = (!is_all).then_some(ClipRange { start, end, step });
        self.pause();
        self.adjust(STEP, |p| p.range = range);
        // What was chosen for marking was for the step before.
        self.every = None;
        let frame = self.on_a_step(self.frame);
        // Not with `show`, which would end the change.
        if frame != self.frame {
            self.frame = frame;
            self.leave_frame();
        }
        self.resizing = None;
    }

    /// The part to use so that a first point in this frame counts, if it would not with
    /// the part as it is. The first point is the one that was clicked, and time counts from
    /// it. Once there are points, the steps stay where they are.
    pub(super) fn part_to_begin_at(&self, frame: usize) -> Option<ClipRange> {
        let range = self.project().range?;
        let is_free = self.is_in_part(frame) && self.first_mark(0).is_none();
        if !is_free || range.uses(frame) {
            return None;
        }
        let step = range.step.get();
        // As with another step size, a start this small was not set by the user.
        let start = if range.start < step { 0 } else { range.start };
        let start = start + (frame - start) % step;
        Some(ClipRange { start, ..range })
    }

    /// Whether a point put in this frame would be on the graph.
    pub fn would_count(&self, frame: usize) -> bool {
        self.uses(frame) || self.part_to_begin_at(frame).is_some()
    }

    /// The first frame from this one on in which any object has a mark.
    fn first_mark(&self, from: usize) -> Option<usize> {
        let objects = self.project().objects.iter();
        let first = objects.filter_map(|object| object.marks.range(from..).next());
        first.map(|(frame, _)| *frame).min()
    }

    /// The nearest frame that is a whole number of steps from the start of the part, also
    /// outside that part.
    pub fn on_a_step(&self, frame: usize) -> usize {
        let step = self.step_size();
        let past = self.steps_from_first(frame);
        self.at_step(past.0 + i128::from(2 * past.1 >= step as i128))
    }

    /// Whole steps from the first frame that is on one, and how many frames are left over.
    fn steps_from_first(&self, frame: usize) -> (i128, i128) {
        let step = self.step_size() as i128;
        let away = frame as i128 - self.first_on_a_step() as i128;
        (away.div_euclid(step), away.rem_euclid(step))
    }

    fn first_on_a_step(&self) -> usize {
        self.used_part().0 % self.step_size()
    }

    fn at_step(&self, steps: i128) -> usize {
        let (first, step) = (self.first_on_a_step(), self.step_size());
        // A project from elsewhere can have a step longer than the clip.
        let most = self.clip.last().saturating_sub(first) / step;
        first + steps.clamp(0, most as i128) as usize * step
    }

    /// Move by a number of steps, stopping any playback.
    pub fn step_by(&mut self, steps: isize) {
        self.pause();
        if steps == 0 {
            return;
        }
        let (now, over) = self.steps_from_first(self.frame);
        // Back from between two of them, the one before is already a step away.
        let now = now + i128::from(over > 0 && steps < 0);
        self.show(self.at_step(now + steps as i128));
    }

    /// Show the nearest frame on a step, as for a hand on the tape.
    pub fn show_near(&mut self, frame: usize) {
        self.pause();
        self.show(self.on_a_step(frame));
    }

    /// Show the first or the last frame of the part used that counts.
    pub fn show_end(&mut self, which: End) {
        self.pause();
        let (start, end) = self.used_part();
        self.show_nearest_used(if which == End::First { start } else { end });
    }

    /// Frames from one mark by hand to the next.
    pub fn frames_a_click(&self) -> usize {
        self.every().saturating_mul(self.step_size())
    }

    /// The same, as near as whole steps come to it.
    pub fn set_frames_a_click(&mut self, frames: usize) {
        let step = self.step_size();
        self.set_every(frames.saturating_add(step / 2) / step);
    }

    /// Go to the frame with this number, whether it is on a step or not. Otherwise say
    /// what can be typed.
    pub fn go_to_frame(&mut self, text: &str) -> Result<(), String> {
        let last = self.clip.last();
        let frame = text.trim().parse().ok().filter(|frame| *frame <= last);
        let frame = frame.ok_or_else(|| format!("Type a whole number from 0 to {last}."))?;
        self.pause();
        self.show(frame);
        Ok(())
    }

    /// Go to the frame nearest to a time, as the clock and the graph count it.
    pub fn go_to_time(&mut self, text: &str) -> Result<(), String> {
        let last = self.clip.last();
        let refused = || {
            let (first, last) = (self.clock(0), self.clock(last));
            format!("Type a time from {first} to {last}.")
        };
        let (time, thousands) = seconds(text).ok_or_else(refused)?;
        let frame = self.frame_at(time).ok_or_else(refused)?;
        if thousands.is_some_and(|time| self.frame_at(time).is_some()) {
            return Err(match notation::now().style.decimal {
                Decimal::Point => "Type a point and not a comma. This could be two numbers.",
                Decimal::Comma => "Type a comma and not a point. This could be two numbers.",
            }
            .into());
        }
        self.pause();
        self.show(frame);
        Ok(())
    }

    /// The frame nearest to a time on the graph, if the clip goes on for so long.
    fn frame_at(&self, time: f64) -> Option<usize> {
        let last = self.clip.last();
        // The clock rounds, and what it says has to be taken.
        let slack = 0.5 * (self.time(last) - self.time(0)) / last.max(1) as f64 + 0.001;
        let all = self.time(0) - slack..=self.time(last) + slack;
        let away = |frame: &usize| (self.time(*frame) - time).abs();
        let nearest = (0..=last).min_by(|a, b| away(a).total_cmp(&away(b)));
        nearest.filter(|_| all.contains(&time))
    }
}

/// A time that was typed, in seconds. Without a unit it is in the one on show. A comma does as
/// well as a point. If the one that was not chosen could also stand between thousands, that
/// number comes with it.
fn seconds(text: &str) -> Option<(f64, Option<f64>)> {
    let text = text.trim();
    let units = [Time::Milliseconds, Time::Minutes, Time::Seconds].into_iter();
    let mut units = units.filter_map(|unit| Some((text.strip_suffix(unit.symbol())?, unit)));
    let (text, unit) = units.next().unwrap_or((text, notation::now().units.time));
    let text = text.trim_end();
    let turn = Units {
        time: unit,
        ..Units::default()
    };
    let turn = turn.turn("s");
    let text = text.replace('−', "-");
    let is_plain = |c: char| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | ',');
    // Or "inf" and "nan" would be numbers.
    if !text.chars().all(is_plain) {
        return None;
    }
    let time: f64 = text.replace(',', ".").parse().ok()?;
    let between = match notation::now().style.decimal {
        Decimal::Point => ',',
        Decimal::Comma => '.',
    };
    let groups = text
        .split_once(between)
        .filter(|(_, after)| after.len() == 3);
    let thousands = groups.and_then(|(before, after)| format!("{before}{after}").parse().ok());
    let thousands = thousands.map(|time| turn.back(time));
    time.is_finite().then(|| (turn.back(time), thousands))
}
