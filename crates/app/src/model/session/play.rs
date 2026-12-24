//! Moving through the clip.

use super::Session;

impl Session {
    /// The frame asked for.
    pub fn frame(&self) -> usize {
        self.frame
    }

    pub fn show(&mut self, frame: usize) {
        self.frame = frame.min(self.clip.last());
    }

    /// Move by a number of frames, stopping any playback.
    pub fn step_by(&mut self, frames: isize) {
        self.pause();
        self.show(self.frame.saturating_add_signed(frames));
    }

    /// Show the tracked frame nearest to a time on the graph.
    pub fn show_time(&mut self, time: f64) {
        self.pause();
        let away = |t: f64| (t - time).abs();
        let rows = &self.worked.analysis.rows;
        let nearest = rows
            .iter()
            .min_by(|a, b| away(a.state.time).total_cmp(&away(b.state.time)));
        if let Some(frame) = nearest.map(|row| row.frame) {
            self.show(frame);
        }
    }

    pub fn is_playing(&self) -> bool {
        self.playing.is_some()
    }

    pub fn pause(&mut self) {
        self.playing = None;
    }

    pub fn play(&mut self) {
        if self.is_settled() {
            if self.frame == self.clip.last() {
                self.frame = 0;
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
        self.frame = shown.saturating_sub(1).max(self.frame);
        self.playing = (self.frame < self.clip.last()).then_some(at);
    }
}
