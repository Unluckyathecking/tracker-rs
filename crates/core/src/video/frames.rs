//! Pictures in order, each with its number and exact time.

use super::VideoError;
use crate::image::Yuv;
use std::fmt;

/// What to turn each picture into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// Full-size YUV 4:2:0 with brightness from 16 to 235, for tracking.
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
pub struct Frames(Box<dyn Iterator<Item = Result<Frame, VideoError>> + Send>);

impl Frames {
    pub fn new(pictures: impl Iterator<Item = Result<Frame, VideoError>> + Send + 'static) -> Self {
        Self(Box::new(pictures))
    }
}

impl Iterator for Frames {
    type Item = Result<Frame, VideoError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }
}

impl fmt::Debug for Frames {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Frames")
    }
}
