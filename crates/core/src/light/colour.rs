//! From stored video values to red, green, blue and overall brightness.

use crate::image::Yuv;
use crate::video::Video;
use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

/// Brightness from 0 to 255. Noise and compression can carry a colour a little
/// outside that, and it is left there so that averages stay true.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    /// Luma: the brightness plane of the video. Mostly green, with very little
    /// blue, in the proportions of the [`Matrix`].
    pub overall: f64,
}

/// How much of each colour makes up the overall brightness.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Matrix {
    /// Recommendation ITU-R BT.601, for standard definition.
    Bt601,
    /// Recommendation ITU-R BT.709, for high definition.
    Bt709,
}

/// Which stored values mean black and white.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Range {
    /// Black is 16 and white is 235. Nearly all video.
    Limited,
    /// Black is 0 and white is 255.
    Full,
}

/// How colours were turned into stored values. A [`Yuv`] picture does not say,
/// so whoever opened the video has to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Encoding {
    pub matrix: Matrix,
    pub range: Range,
}

/// Why light cannot be measured in a clip.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[error(
    "Light cannot be measured in this video. It is an HDR video, which stores brightness in a \
     different way. Turn off HDR in the camera's settings and film it again. Following an object \
     still works."
)]
pub struct HdrError;

impl fmt::Display for Encoding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let matrix = match self.matrix {
            Matrix::Bt601 => "BT.601",
            Matrix::Bt709 => "BT.709",
        };
        let range = match self.range {
            Range::Limited => "limited",
            Range::Full => "full",
        };
        write!(f, "{matrix} colour, {range} range")
    }
}

impl Matrix {
    /// Weights of red and blue in the overall brightness. Green has the rest.
    fn weights(self) -> (f64, f64) {
        match self {
            Self::Bt601 => (0.299, 0.114),
            Self::Bt709 => (0.2126, 0.0722),
        }
    }
}

impl Encoding {
    /// What video of this size normally uses. Only a guess, for files that do
    /// not say. HDR video is refused, as its brightness would come out wrong. It
    /// is not recognised if the file does not say it is HDR.
    pub fn usual(video: &Video) -> Result<Self, HdrError> {
        if video.hdr {
            return Err(HdrError);
        }
        let (width, height) = (video.width, video.height);
        let high_definition = width.min(height) >= 720 || width.max(height) >= 1280;
        Ok(Self {
            matrix: if high_definition {
                Matrix::Bt709
            } else {
                Matrix::Bt601
            },
            range: Range::Limited,
        })
    }

    /// Convert a stored brightness and two colour values.
    pub fn light(self, [y, cb, cr]: [f64; 3]) -> Light {
        let (black, luma, chroma) = match self.range {
            Range::Limited => (16.0, 219.0, 224.0),
            Range::Full => (0.0, 255.0, 255.0),
        };
        let y = (y - black) / luma;
        let (cb, cr) = ((cb - 128.0) / chroma, (cr - 128.0) / chroma);
        let (kr, kb) = self.matrix.weights();
        // The standards define Cb = (B - Y) / (2 - 2 Kb), and Cr alike.
        let red = y + 2.0 * (1.0 - kr) * cr;
        let blue = y + 2.0 * (1.0 - kb) * cb;
        let green = (y - kr * red - kb * blue) / (1.0 - kr - kb);
        Light {
            red: 255.0 * red,
            green: 255.0 * green,
            blue: 255.0 * blue,
            overall: 255.0 * y,
        }
    }

    /// Whether any colour is at the top of its scale, where more light would not
    /// show. A pure red lamp gets there while the overall brightness is low.
    pub(super) fn is_clipped(self, stored: [f64; 3]) -> bool {
        // Rounding the three stored values can cost a colour this much.
        const ROUNDING: f64 = 2.0;
        let light = self.light(stored);
        let top = light.red.max(light.green).max(light.blue);
        top.max(light.overall) >= 255.0 - ROUNDING
    }
}

/// A running mean of stored values.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Mean {
    stored: [f64; 3],
    clipped: f64,
    weight: f64,
}

impl Mean {
    pub fn add(&mut self, stored: [f64; 3], weight: f64, encoding: Encoding) {
        for (sum, value) in self.stored.iter_mut().zip(stored) {
            *sum += weight * value;
        }
        if encoding.is_clipped(stored) {
            self.clipped += weight;
        }
        self.weight += weight;
    }

    /// The mean light, and the share of it from overexposed pixels.
    pub fn finish(self, encoding: Encoding) -> Option<(Light, f64)> {
        let share = |sum: f64| sum / self.weight;
        (self.weight > 0.0).then(|| {
            let light = encoding.light(self.stored.map(share));
            (light, share(self.clipped))
        })
    }
}

/// Stored values at a whole pixel, which must be inside the picture.
///
/// The colour planes are half size. As in nearly all video, their columns are
/// taken to line up with every other brightness column, and their rows to lie
/// midway between two.
pub(super) fn stored(image: &Yuv, x: usize, y: usize) -> [f64; 3] {
    let (luma, width, _) = image.plane(0);
    let next_x = x / 2 + x % 2;
    let next_y = if y.is_multiple_of(2) {
        (y / 2).saturating_sub(1)
    } else {
        y / 2 + 1
    };
    let colour = |plane: usize| {
        let (values, w, h) = image.plane(plane);
        let row = |y: usize| {
            let at = |x: usize| f64::from(values[y.min(h - 1) * w + x.min(w - 1)]);
            (at(x / 2) + at(next_x)) / 2.0
        };
        0.75 * row(y / 2) + 0.25 * row(next_y)
    };
    [f64::from(luma[y * width + x]), colour(1), colour(2)]
}
