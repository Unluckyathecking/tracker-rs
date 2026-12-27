//! What a video holds, and who decodes it.

use super::{Frames, Picture, Ratio, Times, VideoError};
use crate::sequence::Numbered;
use std::fmt::Debug;
use std::path::PathBuf;
use std::sync::Arc;

/// The largest picture worth believing: twice 8K each way, and 64 million pixels.
const MAX_SIDE: usize = 16_384;
pub const MAX_PIXELS: usize = 1 << 26;

/// Real pixels are at most about twice as wide as high, or the reverse.
const PIXEL_SHAPES: std::ops::RangeInclusive<f64> = 0.25..=4.0;

/// Numbered pictures are played this many a second, counting those missing. Nobody has said
/// how fast they were taken, so nothing may be worked out from it.
pub const PICTURE_RATE: f64 = 10.0;

/// Something that decodes one clip.
pub trait Source: Debug + Send + Sync {
    /// Pictures in order from frame `start`, which the clip has, to its end.
    fn frames(&self, video: &Video, start: usize, picture: Picture) -> Result<Frames, VideoError>;
}

/// A clip: its size, the time of every frame, and its pictures from any of them on.
#[derive(Clone, Debug)]
pub struct Video {
    /// Where the file is, or the first of several. In a browser, which does not say, only its name.
    pub path: PathBuf,
    /// Size as shown, after any rotation, with square pixels.
    pub width: usize,
    pub height: usize,
    times: Times,
    source: Arc<dyn Source>,
    numbered: Option<Numbered>,
}

impl Video {
    pub fn new(
        path: PathBuf,
        (width, height): (usize, usize),
        times: Times,
        source: Arc<dyn Source>,
    ) -> Self {
        Self {
            path,
            width,
            height,
            times,
            source,
            numbered: None,
        }
    }

    /// Say that these are pictures with numbers in their names.
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn with_numbers(self, numbered: Numbered) -> Self {
        Self {
            numbered: Some(numbered),
            ..self
        }
    }

    /// Which numbers its pictures have, if it is not a video but pictures in files of their
    /// own. Their times are made up, as [`PICTURE_RATE`] says.
    pub fn numbered(&self) -> Option<&Numbered> {
        self.numbered.as_ref()
    }

    pub fn frame_count(&self) -> usize {
        self.times.count()
    }

    /// Seconds from the first frame to frame `index`, or to the last one.
    pub fn time(&self, index: usize) -> f64 {
        let i = index.min(self.frame_count() - 1);
        self.times.stamp(i) - self.times.stamp(0)
    }

    /// Mean frames a second, or 0 if nothing tells.
    pub fn rate(&self) -> f64 {
        let last = self.frame_count() - 1;
        if last == 0 || self.numbered.is_some() {
            0.0
        } else {
            last as f64 / self.time(last)
        }
    }

    /// Decode from frame `start` to the end of the file.
    pub fn frames(&self, start: usize, picture: Picture) -> Result<Frames, VideoError> {
        let start = start.min(self.frame_count() - 1);
        let frames = self.source.frames(self, start, picture)?;
        Ok(frames.expecting(start..self.frame_count()))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(super) fn times(&self) -> &Times {
        &self.times
    }
}

/// Size with square pixels, from the size stored and the shape of its pixels. The
/// numbers come from the file, so check them before anything is allocated.
pub fn shown_size(
    width: usize,
    height: usize,
    pixel_shape: Option<Ratio>,
) -> Result<(usize, usize), VideoError> {
    let shape = pixel_shape.map_or(1.0, Ratio::value);
    if !PIXEL_SHAPES.contains(&shape) {
        let message = "It claims an impossible pixel shape.";
        return Err(VideoError::Unreadable(message.into()));
    }
    let side = 1..=MAX_SIDE;
    let sound = |w: usize, h: usize| side.contains(&w) && side.contains(&h) && w * h <= MAX_PIXELS;
    if sound(width, height) {
        let square = (width as f64 * shape).round() as usize;
        if sound(square, height) {
            return Ok((square, height));
        }
    }
    let message = format!("Its pictures are too large ({width} x {height}).");
    Err(VideoError::Unreadable(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_from_a_file_are_checked_before_use() {
        let size = |width, height, top, bottom| {
            shown_size(width, height, Some(Ratio { top, bottom })).ok()
        };
        assert_eq!(size(720, 576, 16, 15), Some((768, 576)));
        assert_eq!(size(7680, 4320, 1, 1), Some((7680, 4320)));
        // Too wide, too wide once stretched, too many pixels, empty, absurd shapes.
        assert_eq!(size(20_000, 10, 1, 1), None);
        assert_eq!(size(10_000, 10, 2, 1), None);
        assert_eq!(size(16_000, 16_000, 1, 1), None);
        assert_eq!(size(0, 10, 1, 1), None);
        assert_eq!(size(usize::MAX, usize::MAX, 1, 1), None);
        assert_eq!(size(64, 48, i64::MAX, 1), None);
        assert_eq!(size(64, 48, 1, 9), None);
    }
}
