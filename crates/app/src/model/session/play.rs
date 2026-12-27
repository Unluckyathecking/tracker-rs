//! Moving through the clip.

use super::Session;
use tracker_core::analysis::Row;
use tracker_core::video::PICTURE_RATE;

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

    /// Whether the clip is numbered pictures, whose times the user has to give.
    pub fn has_pictures(&self) -> bool {
        self.project().pictures.is_some()
    }

    /// The same in words, with decimals enough to tell a frame from the next. While nothing
    /// tells when the frames were, it is the number of the frame.
    pub fn clock(&self, frame: usize) -> String {
        if self.project().has_times().is_err() {
            return format!("frame {frame}");
        }
        self.told(self.time(frame))
    }

    /// No time on the clock takes more room than this, wherever it counts from.
    pub fn longest_clock(&self) -> String {
        if self.project().has_times().is_err() {
            return self.clock(self.clip.last());
        }
        self.told(self.time(0) - self.time(self.clip.last()))
    }

    fn told(&self, time: f64) -> String {
        let project = self.project();
        let step = match project.pictures {
            Some(_) => project.time_scale() / PICTURE_RATE,
            None => project.time_scale() / project.clip.rate,
        };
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
        let at = at + seconds.clamp(0.0, 0.1);
        let shown = self.clip.times.partition_point(|t| *t <= at);
        let end = self.used_part().1;
        self.show(shown.saturating_sub(1).max(self.frame).min(end));
        self.playing = (self.frame < end).then_some(at);
    }
}
