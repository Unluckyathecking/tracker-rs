//! Changing the size of the picture.

use super::{Clip, Describe, FilterError, Greys, Moves, Step, within};
use crate::calibration::Lens;
use crate::geom::Point;
use crate::image::Yuv;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Makes the picture larger or smaller, or puts right one that was stretched.
/// A height within half a pixel of the same shape counts as the same shape, and
/// then both directions change by exactly the same factor.
///
/// Any other shape stretches the picture. With a line as the scale, that changes
/// real lengths in other directions than the line's, so it gives a caution.
///
/// Tracking: hardly moves an object, by up to 0.03 of a new pixel for a ball of
/// radius 12 and 0.07 for one of radius 3. Going by its colour, which has half the
/// detail, that is 0.06 and 0.15. But a smaller picture holds less detail, so
/// positions in it are less precise, and a larger one holds no more than before.
/// Track at full size if you can.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resize {
    pub width: usize,
    pub height: usize,
}

/// The largest side and picture that a video may have.
const MOST_SIDE: f64 = 16_384.0;
const MOST_PIXELS: f64 = 64e6;

const STRETCHED: &str = "This size stretches the picture more one way than the other. A length used as the scale is then right only in its own direction. Keep the shape of the picture, unless it was stretched before and this puts it right.";

struct Resized {
    size: Resize,
    /// New size over old.
    scale: (f64, f64),
    /// For brightness and for colour.
    across: [Vec<Mix>; 2],
    down: [Vec<Mix>; 2],
}

/// One new value as a weighted sum of neighbouring old ones.
struct Mix {
    first: usize,
    weights: Vec<f32>,
}

impl Describe for Resize {
    fn example(clip: Clip) -> Self {
        Self {
            width: (2 * clip.width).div_ceil(3),
            height: (2 * clip.height).div_ceil(3),
        }
    }

    fn prepare(&self, clip: Clip) -> Result<Box<dyn Step>, FilterError> {
        let (width, height) = (self.width as f64, self.height as f64);
        within("Width", width, 1.0, MOST_SIDE)?;
        within("Height", height, 1.0, MOST_SIDE)?;
        within("Width times height", width * height, 1.0, MOST_PIXELS)?;
        let (w, h) = (clip.width as f64, clip.height as f64);
        let (sx, sy) = (width / w, height / h);
        let scale = if (height - sx * h).abs() <= 0.5 {
            (sx, sx)
        } else if (width - sy * w).abs() <= 0.5 {
            (sy, sy)
        } else {
            (sx, sy)
        };
        let both = |old: usize, new: usize, scale: f64| {
            [
                mixes(old, new, scale),
                mixes(old.div_ceil(2), new.div_ceil(2), scale),
            ]
        };
        Ok(Box::new(Resized {
            size: *self,
            scale,
            across: both(clip.width, self.width, scale.0),
            down: both(clip.height, self.height, scale.1),
        }))
    }
}

/// Weights that fall off evenly to either side, over at least one old pixel and
/// one new one. Shared out this way, the light of each old pixel keeps its centre
/// exactly when shrinking. Past the edge, the edge pixel repeats.
fn mixes(old: usize, new: usize, scale: f64) -> Vec<Mix> {
    let reach = (1.0 / scale).max(1.0);
    let last = old as isize - 1;
    let mix = |i: usize| {
        let centre = (i as f64 + 0.5) / scale - 0.5;
        let from = (centre - reach).floor() as isize + 1;
        let to = (centre + reach).ceil() as isize - 1;
        let first = from.clamp(0, last);
        let mut weights = vec![0.0; (to.clamp(0, last) - first + 1) as usize];
        for k in from..=to {
            let weight = 1.0 - (k as f64 - centre).abs() / reach;
            weights[(k.clamp(0, last) - first) as usize] += weight;
        }
        let total: f64 = weights.iter().sum();
        Mix {
            first: first as usize,
            weights: weights.iter().map(|w| (w / total) as f32).collect(),
        }
    };
    (0..new).map(mix).collect()
}

impl Step for Resized {
    fn output(&self, clip: Clip) -> Clip {
        Clip {
            width: self.size.width,
            height: self.size.height,
            ..clip
        }
    }

    fn fill(&self, from: &[Arc<Yuv>], plane: usize, top: usize, rows: &mut [u8]) {
        let (old, width, _) = from[0].plane(plane);
        let (across, down) = (&self.across[plane.min(1)], &self.down[plane.min(1)]);
        let mut line = vec![0f32; width];
        for (row, mix) in rows.chunks_exact_mut(across.len()).zip(&down[top..]) {
            line.fill(0.0);
            for (y, weight) in (mix.first..).zip(&mix.weights) {
                for (sum, value) in line.iter_mut().zip(&old[y * width..]) {
                    *sum += weight * f32::from(*value);
                }
            }
            for (new, mix) in row.iter_mut().zip(across) {
                let values = line[mix.first..].iter().zip(&mix.weights);
                let sum: f32 = values.map(|(v, w)| v * w).sum();
                *new = (sum + 0.5) as u8;
            }
        }
    }

    fn greys(&self, old: Greys) -> Greys {
        old
    }

    fn caution(&self, _: Greys) -> Option<&'static str> {
        (self.scale.0 != self.scale.1).then_some(STRETCHED)
    }

    fn moves(&self) -> Option<&dyn Moves> {
        Some(self)
    }
}

impl Moves for Resized {
    fn forward(&self, p: Point) -> Option<Point> {
        Some(Point::new(p.x * self.scale.0, p.y * self.scale.1))
    }

    fn back(&self, p: Point) -> Option<Point> {
        Some(Point::new(p.x / self.scale.0, p.y / self.scale.1))
    }

    fn lens(&self, lens: Lens) -> Option<Lens> {
        let (sx, sy) = self.scale;
        // A stretched round lens is no longer round.
        (lens.bulge == 0.0 || sx == sy).then(|| Lens {
            centre: Point::new(lens.centre.x * sx, lens.centre.y * sy),
            half_diagonal: lens.half_diagonal * (sx * sy).sqrt(),
            ..lens
        })
    }
}
