//! Moving through the clip.

use super::Session;
use tracker_core::analysis::Row;

/// How fast to play. The times on the graph stay the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speed {
    #[default]
    Full,
    Half,
    Quarter,
}

impl Speed {
    pub const ALL: [Self; 3] = [Self::Full, Self::Half, Self::Quarter];

    pub fn name(self) -> &'static str {
        match self {
            Self::Full => "Full speed",
            Self::Half => "Half speed",
            Self::Quarter => "Quarter speed",
        }
    }

    fn factor(self) -> f64 {
        match self {
            Self::Full => 1.0,
            Self::Half => 0.5,
            Self::Quarter => 0.25,
        }
    }
}

impl Session {
    /// The frame asked for.
    pub fn frame(&self) -> usize {
        self.frame
    }

    pub fn show(&mut self, frame: usize) {
        let frame = frame.min(self.clip.last());
        if frame != self.frame {
            self.frame = frame;
            // What is moved in another frame is another change to undo.
            self.history.settle();
            self.resizing = None;
            self.leave_frame();
        }
    }

    /// Move by a number of frames, stopping any playback.
    pub fn step_by(&mut self, frames: isize) {
        self.pause();
        self.show(self.frame.saturating_add_signed(frames));
    }

    /// Show the tracked frame nearest to a time on the graph.
    pub fn show_time(&mut self, time: f64) {
        self.pause();
        if let Some(frame) = self.nearest_row(time).map(|row| row.frame) {
            self.show(frame);
        }
    }

    /// The point nearest to a time on the graph.
    pub(super) fn nearest_row(&self, time: f64) -> Option<Row> {
        let away = |row: &&Row| (row.state.time - time).abs();
        let rows = self.worked.analysis.rows.iter();
        rows.min_by(|a, b| away(a).total_cmp(&away(b))).copied()
    }

    /// When a frame is, in the seconds of the graph.
    pub(super) fn time(&self, frame: usize) -> f64 {
        let project = self.project();
        (self.clip.time(frame) - project.zero().time) * project.time_scale()
    }

    /// The same in words, with decimals enough to tell a frame from the next.
    pub fn clock(&self, frame: usize) -> String {
        self.told(self.time(frame))
    }

    /// No time on the clock takes more room than this, wherever it counts from.
    pub fn longest_clock(&self) -> String {
        self.told(self.time(0) - self.time(self.clip.last()))
    }

    fn told(&self, time: f64) -> String {
        let project = self.project();
        let step = project.time_scale() / project.clip.rate;
        let digits = (1.0 - step.log10().floor()).clamp(3.0, 6.0) as usize;
        let text = format!("{time:.digits$} s");
        text.replace('-', "−")
    }

    pub fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    pub fn pause(&mut self) {
        self.playing = None;
    }

    /// Play what is left of the part used, or all of it again.
    pub fn play(&mut self) {
        if self.is_settled() {
            let (start, end) = self.used_part();
            if !(start..end).contains(&self.frame) {
                self.show(start);
            }
            self.playing = Some(self.clip.time(self.frame));
        }
    }

    /// Move playback on by `seconds`. It waits until the picture asked for is
    /// `ready`, so that a slow computer plays slowly and skips nothing.
    pub fn tick(&mut self, seconds: f64, ready: bool) {
        let Some(at) = self.playing.filter(|_| ready) else {
            return;
        };
        // After a pause of the whole program, do not leap ahead.
        let at = at + seconds.clamp(0.0, 0.1) * self.speed.factor();
        let (start, end) = self.used_part();
        // However slow the screen, the last frame is seen before the first comes again.
        let ended = self.frame >= end && at >= self.clip.time(end) + self.gap_before(end);
        if self.looping && ended {
            self.show(start);
            self.playing = Some(self.clip.time(start));
            return;
        }
        let shown = self.clip.times.partition_point(|t| *t <= at);
        self.show(shown.saturating_sub(1).max(self.frame).min(end));
        self.playing = (self.looping || self.frame < end).then_some(at);
    }

    /// Seconds of the clip from the frame before to this one. The last frame of a loop
    /// stays for as long.
    fn gap_before(&self, frame: usize) -> f64 {
        let before = self.clip.time(frame.saturating_sub(1));
        self.clip.time(frame) - before
    }

    pub fn speed(&self) -> Speed {
        self.speed
    }

    pub fn set_speed(&mut self, speed: Speed) {
        self.speed = speed;
    }

    /// Whether the part used plays again from its start when it ends.
    pub fn is_looping(&self) -> bool {
        self.looping
    }

    pub fn set_looping(&mut self, looping: bool) {
        self.looping = looping;
    }

    /// Go to what was typed: `45` is a frame, and `1.5 s` a time on the graph. If
    /// there is no such place, say why.
    pub fn go_to_typed(&mut self, text: &str) -> Result<(), String> {
        let last = self.clip.last();
        let frame = match read_place(text).ok_or(EXAMPLE)? {
            Place::Frame(frame) if frame <= last => frame,
            Place::Frame(_) => return Err(format!("The last frame is {last}.")),
            Place::Time(time) => self.frame_at(time).ok_or_else(|| {
                let (first, last) = (self.clock(0), self.clock(last));
                format!("The clip runs from {first} to {last}.")
            })?,
        };
        self.pause();
        self.show(frame);
        Ok(())
    }

    /// The frame nearest to a time on the graph, if the clip is running then.
    fn frame_at(&self, time: f64) -> Option<usize> {
        let away = |frame: usize| (self.time(frame) - time).abs();
        let frames = 0..=self.clip.last();
        let nearest = frames.min_by(|a, b| away(*a).total_cmp(&away(*b)))?;
        // The clock rounds, so what it says of the last frame can be just after it.
        let near = self.project().time_scale() * self.gap_before(self.clip.last());
        (away(nearest) <= near).then_some(nearest)
    }
}

const EXAMPLE: &str = "Type a frame, such as 45, or a time, such as 1.5 s.";

#[derive(Debug, PartialEq)]
enum Place {
    Frame(usize),
    Time(f64),
}

/// A whole number is a frame. A time has a unit or a decimal point.
fn read_place(text: &str) -> Option<Place> {
    let text = text.trim();
    let text = text.strip_prefix("frame").unwrap_or(text).trim_start();
    if let Ok(frame) = text.parse() {
        return Some(Place::Frame(frame));
    }
    let (number, unit) = if let Some(number) = text.strip_suffix("ms") {
        (number, 1e-3)
    } else if let Some(number) = text.strip_suffix('s') {
        (number, 1.0)
    } else if text.contains('.') {
        (text, 1.0)
    } else {
        return None;
    };
    let number = number.trim_end().replace('−', "-").replace(',', ".");
    let time = number.parse::<f64>().ok()? * unit;
    time.is_finite().then_some(Place::Time(time))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_typed_is_a_frame_or_a_time() {
        for (text, place) in [
            ("45", Place::Frame(45)),
            (" frame 45 ", Place::Frame(45)),
            ("1.5 s", Place::Time(1.5)),
            ("1.5", Place::Time(1.5)),
            ("2s", Place::Time(2.0)),
            ("1,5 s", Place::Time(1.5)),
            ("−0.04 s", Place::Time(-0.04)),
            ("250 ms", Place::Time(0.25)),
        ] {
            assert_eq!(read_place(text), Some(place), "{text}");
        }
        // 1,000 could be a thousand or one.
        for text in ["", "s", "-3", "1,000", "NaN s", "inf s", "1e999 s", "ball"] {
            assert_eq!(read_place(text), None, "{text}");
        }
    }
}
