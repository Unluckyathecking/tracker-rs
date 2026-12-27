//! A PNG as a clip of one frame. The ffmpeg that comes with the program cannot read them,
//! as it is built without other libraries.

use super::decode::colour_matrix;
use super::shown_size;
use super::{Frame, Frames, MAX_PIXELS, Picture, Ratio, Source, Times, Video, VideoError};
use crate::image::Yuv;
use resvg::tiny_skia::Pixmap;
use std::fmt;
use std::path::Path;
use std::sync::Arc;

/// Red, green, blue and one more byte for each pixel. What is see-through is on black.
struct Png {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

impl fmt::Debug for Png {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Png({} x {})", self.width, self.height)
    }
}

pub fn open(path: &Path) -> Result<Video, VideoError> {
    let file = std::fs::read(path)?;
    let refused = |why: &str| VideoError::Unreadable(why.into());
    // Its size comes first, and is looked at before there is room made for it.
    let number = |at: usize| Some(u32::from_be_bytes(file.get(at..at + 4)?.try_into().ok()?));
    let stated = number(16).zip(number(20));
    let (width, height) = stated.ok_or_else(|| refused("The picture is damaged."))?;
    let (width, height) = shown_size(width as usize, height as usize, None)?;
    if width.saturating_mul(height) > MAX_PIXELS {
        return Err(refused("The picture is too large."));
    }
    let read = Pixmap::decode_png(&file).map_err(|why| VideoError::Unreadable(why.to_string()))?;
    let png = Png {
        width: read.width() as usize,
        height: read.height() as usize,
        rgba: read.take(),
    };
    let size = shown_size(png.width, png.height, None)?;
    let base = Ratio { top: 1, bottom: 25 };
    let times = Times::new(base, vec![0]).ok_or_else(|| refused("It holds no frames."))?;
    Ok(Video::new(path.to_owned(), size, times, Arc::new(png)))
}

impl Source for Png {
    fn frames(&self, _: &Video, _: usize, picture: Picture) -> Result<Frames, VideoError> {
        let (width, height) = picture.size(self.width, self.height);
        let data = match picture {
            Picture::Yuv => self.yuv(),
            Picture::Rgba { .. } => self.shrunk(width, height),
        };
        let frame = Frame {
            index: 0,
            time: 0.0,
            width,
            height,
            data,
        };
        Ok(Frames::new(std::iter::once(Ok(frame))))
    }
}

impl Png {
    /// Mean colour of a block of pixels.
    fn mean(&self, across: std::ops::Range<usize>, down: std::ops::Range<usize>) -> [f64; 3] {
        let mut sum = [0.0; 3];
        let count = (across.len() * down.len()).max(1) as f64;
        for y in down {
            for x in across.clone() {
                let pixel = &self.rgba[4 * (y * self.width + x)..];
                for (sum, colour) in sum.iter_mut().zip(pixel) {
                    *sum += f64::from(*colour);
                }
            }
        }
        sum.map(|sum| sum / count)
    }

    /// As a video of this size stores it, with black at 16 and white at 235.
    fn yuv(&self) -> Vec<u8> {
        let (red, blue) = match colour_matrix(self.width, self.height) {
            "bt709" => (0.2126, 0.0722),
            _ => (0.299, 0.114),
        };
        let luma = |[r, g, b]: [f64; 3]| red * r + (1.0 - red - blue) * g + blue * b;
        let (w, h) = (self.width, self.height);
        let mut data = Vec::with_capacity(Yuv::byte_len(w, h));
        for y in 0..h {
            for x in 0..w {
                let light = luma(self.mean(x..x + 1, y..y + 1));
                data.push((16.0 + light * 219.0 / 255.0).round() as u8);
            }
        }
        for (channel, share) in [(2, blue), (0, red)] {
            for y in (0..h).step_by(2) {
                for x in (0..w).step_by(2) {
                    // Video keeps the colour of every other column, at that column, so what
                    // is on its left counts as much as what is on its right.
                    let column = |x: usize| self.mean(x..x + 1, y..(y + 2).min(h));
                    let sides = [column(x.saturating_sub(1)), column((x + 1).min(w - 1))];
                    let middle = column(x);
                    let colour: [f64; 3] = std::array::from_fn(|c| {
                        0.5 * middle[c] + 0.25 * (sides[0][c] + sides[1][c])
                    });
                    let by = (colour[channel] - luma(colour)) / (2.0 * (1.0 - share));
                    data.push((128.0 + by * 224.0 / 255.0).round() as u8);
                }
            }
        }
        data
    }

    fn shrunk(&self, width: usize, height: usize) -> Vec<u8> {
        let mut data = Vec::with_capacity(4 * width * height);
        let part = |k: usize, of: usize, all: usize| {
            let from = k * all / of;
            from..((k + 1) * all / of).max(from + 1)
        };
        for y in 0..height {
            for x in 0..width {
                let colour = self.mean(part(x, width, self.width), part(y, height, self.height));
                data.extend(colour.map(|colour| colour.round() as u8));
                data.push(255);
            }
        }
        data
    }
}
