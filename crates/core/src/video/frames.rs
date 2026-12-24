//! Pictures in order, each with its number and exact time.

use super::VideoError;
use crate::image::Yuv;
use std::fmt;
use std::mem::replace;
use std::ops::Range;

/// What to turn each picture into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// Full-size YUV 4:2:0, for tracking.
    Yuv,
    /// RGBA no wider than this, for showing.
    Rgba { max_width: usize },
}

impl Picture {
    /// Size of this kind of picture from a clip of the size given.
    pub fn size(self, width: usize, height: usize) -> (usize, usize) {
        match self {
            Self::Rgba { max_width } if width > max_width => {
                (max_width.max(1), (height * max_width / width).max(1))
            }
            _ => (width, height),
        }
    }

    /// Bytes in a picture of this kind, `width` by `height`.
    pub fn bytes(self, width: usize, height: usize) -> usize {
        match self {
            Self::Yuv => Yuv::byte_len(width, height),
            Self::Rgba { .. } => 4 * width * height,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub index: usize,
    /// Seconds since the first frame.
    pub time: f64,
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Frame {
    /// For frames asked for as [`Picture::Yuv`].
    pub fn into_yuv(self) -> Option<Yuv> {
        Yuv::new(self.width, self.height, self.data)
    }
}

/// Pictures in order. Decoding stops when this is dropped.
pub struct Frames {
    pictures: Box<dyn Iterator<Item = Result<Frame, VideoError>> + Send>,
    /// Numbers of the frames still to come.
    expected: Range<usize>,
    missing: usize,
    /// Whether the last thing to come was an error. It explains itself, so the frames
    /// it kept from coming are not counted.
    failed: bool,
}

impl Frames {
    /// For a [`Source`](super::Source) to return. [`Video::frames`](super::Video::frames)
    /// then says which to expect, and any others are left out.
    pub fn new(pictures: impl Iterator<Item = Result<Frame, VideoError>> + Send + 'static) -> Self {
        Self {
            pictures: Box::new(pictures),
            expected: 0..0,
            missing: 0,
            failed: false,
        }
    }

    pub(super) fn expecting(self, expected: Range<usize>) -> Self {
        Self { expected, ..self }
    }

    /// Stop before frame `end`, and count nothing from there on as missing.
    pub(crate) fn until(self, end: usize) -> Self {
        let end = end.min(self.expected.end);
        let expected = self.expected.start..end;
        Self { expected, ..self }
    }

    /// How many frames so far had a picture that could not be decoded. They are
    /// passed over, and the frames after them keep their own numbers and times.
    ///
    /// Always 0 for a file that does not state every time, as some `.mpg` and `.avi`
    /// files do not. Its frames are known only by decoding them.
    pub fn missing(&self) -> usize {
        self.missing
    }

    /// What to tell the user about them.
    pub fn note(&self) -> Option<String> {
        match self.missing {
            0 => None,
            1 => Some("1 picture could not be read and was skipped.".into()),
            n => Some(format!("{n} pictures could not be read and were skipped.")),
        }
    }
}

impl Iterator for Frames {
    type Item = Result<Frame, VideoError>;

    fn next(&mut self) -> Option<Self::Item> {
        let next = self.pictures.next();
        let had_failed = replace(&mut self.failed, matches!(next, Some(Err(_))));
        let end = self.expected.end;
        let reached = match &next {
            Some(Ok(frame)) => frame.index.min(end),
            Some(Err(_)) => return next,
            None if had_failed => return None,
            None => end,
        };
        self.missing += reached.saturating_sub(self.expected.start);
        self.expected.start = self.expected.start.max(reached + 1);
        next.filter(|_| reached < end)
    }
}

impl fmt::Debug for Frames {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Frames")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_that_never_came_are_counted() {
        let frame = |index| {
            Ok(Frame {
                index,
                time: 0.0,
                width: 0,
                height: 0,
                data: Vec::new(),
            })
        };
        // Of frames 2 to 9, numbers 4, 5 and 9 are missing.
        let pictures = vec![
            frame(2),
            frame(3),
            Err(VideoError::NotYet),
            frame(6),
            frame(7),
            frame(8),
        ];
        let mut frames = Frames::new(pictures.into_iter()).expecting(2..10);
        assert!(frames.by_ref().take(3).count() == 3 && frames.missing() == 0);
        assert_eq!(frames.note(), None);
        assert!(frames.next().is_some() && frames.missing() == 2);
        assert_eq!(frames.by_ref().count(), 2);
        // Asking again after the end changes nothing.
        assert!(frames.next().is_none() && frames.missing() == 3);
        let note = "3 pictures could not be read and were skipped.";
        assert_eq!(frames.note().unwrap(), note);
        // Only 4 matters to someone who stops there, and 5 is not what they asked for.
        let pictures = vec![frame(2), frame(3), frame(6), frame(7)];
        let frames = Frames::new(pictures.into_iter()).expecting(2..10);
        let mut frames = frames.until(5);
        assert_eq!(frames.by_ref().count(), 2);
        assert!(frames.next().is_none() && frames.missing() == 1);
    }
}
