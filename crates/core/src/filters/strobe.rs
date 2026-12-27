//! A picture as if lit by a flashing lamp.

use super::{
    Clip, Describe, FilterError, Greys, MOST_FRAMES, Object, Step, first_for_gaps, within,
};
use crate::image::Yuv;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Shows the object, in full colour, at its places in every so many frames as
/// well as where it is now. Equal steps in time make the spacing show the speed.
///
/// Tracking: not for measuring. The object itself is not changed where it stands
/// clear of its other images, but where they overlap its centre is dragged
/// towards them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strobe {
    /// Frames from one flash to the next. Frame 0 is always lit.
    pub every: usize,
    /// How many flashes to show, from 1 to 50. Older ones go out.
    pub flashes: usize,
    pub object: Object,
}

impl Describe for Strobe {
    fn example(_: Clip) -> Self {
        Self {
            every: 1,
            flashes: 5,
            object: Object::Light,
        }
    }

    fn prepare(&self, _: Clip) -> Result<Box<dyn Step>, FilterError> {
        let most = 10_000.0;
        within("The frames between flashes", self.every as f64, 1.0, most)?;
        let most = MOST_FRAMES as f64;
        within("The number of flashes", self.flashes as f64, 1.0, most)?;
        Ok(Box::new(*self))
    }
}

impl Step for Strobe {
    /// The current frame, then the flashes.
    fn needs(&self, index: usize) -> Vec<usize> {
        let latest = index / self.every;
        let oldest = (latest + 1).saturating_sub(self.flashes);
        let flashes = (oldest..=latest).map(|n| n * self.every);
        std::iter::once(index)
            .chain(flashes.filter(|i| *i != index))
            .collect()
    }

    fn most_needed(&self) -> usize {
        self.flashes + 1
    }

    fn fill_gaps(&self, from: Vec<Option<Arc<Yuv>>>) -> Option<Vec<Arc<Yuv>>> {
        first_for_gaps(from)
    }

    fn fill(&self, from: &[Arc<Yuv>], plane: usize, top: usize, rows: &mut [u8]) {
        let (now, width, _) = from[0].plane(plane);
        rows.copy_from_slice(&now[top * width..][..rows.len()]);
        for (y, row) in rows.chunks_exact_mut(width).enumerate() {
            if plane == 0 {
                self.brightness(from, top + y, row);
            } else {
                self.colour(from, plane, top + y, row);
            }
        }
    }

    fn greys(&self, old: Greys) -> Greys {
        old
    }

    fn caution(&self, _: Greys) -> Option<&'static str> {
        Some(
            "The images from earlier flashes can be mistaken for the object. Track it without this filter.",
        )
    }
}

impl Strobe {
    fn brightness(&self, from: &[Arc<Yuv>], y: usize, row: &mut [u8]) {
        for picture in &from[1..] {
            let old = &picture.plane(0).0[y * row.len()..];
            for (new, old) in row.iter_mut().zip(old) {
                *new = match self.object {
                    Object::Light => (*old).max(*new),
                    Object::Dark => (*old).min(*new),
                };
            }
        }
    }

    /// Colour comes from the frame that stands out most over the four pixels, or
    /// fewer at an odd edge, that share it.
    fn colour(&self, from: &[Arc<Yuv>], plane: usize, y: usize, row: &mut [u8]) {
        let mut chosen: Vec<i16> = row.iter().map(|v| i16::from(*v)).collect();
        let mut best = vec![i16::MIN; row.len()];
        let mut other = vec![0; row.len()];
        for picture in from {
            let (luma, width, height) = picture.plane(0);
            let upper = &luma[2 * y * width..][..width];
            let lower = &luma[(2 * y + 1).min(height - 1) * width..][..width];
            total(upper, lower, &mut other);
            if self.object == Object::Dark {
                other.iter_mut().for_each(|v| *v = -*v);
            }
            let old = &picture.plane(plane).0[y * row.len()..];
            choose(old, &other, &mut chosen, &mut best);
        }
        for (new, chosen) in row.iter_mut().zip(chosen) {
            *new = chosen as u8;
        }
    }
}

// These two loops are most of the cost. They stay in 16 bits and never jump, so
// that the compiler can work on many values at once.

/// Total brightness of the pixels under each colour value.
fn total(upper: &[u8], lower: &[u8], out: &mut [i16]) {
    let pairs = upper.chunks_exact(2).zip(lower.chunks_exact(2));
    for (out, (a, b)) in out.iter_mut().zip(pairs) {
        *out = i16::from(a[0]) + i16::from(a[1]) + i16::from(b[0]) + i16::from(b[1]);
    }
    if let ([a], [b]) = (
        upper.chunks_exact(2).remainder(),
        lower.chunks_exact(2).remainder(),
    ) {
        out[upper.len() / 2] = i16::from(*a) + i16::from(*b);
    }
}

/// Take the old value wherever it beats the best so far.
fn choose(old: &[u8], other: &[i16], chosen: &mut [i16], best: &mut [i16]) {
    let count = chosen.len();
    let (old, other, best) = (&old[..count], &other[..count], &mut best[..count]);
    for i in 0..count {
        // All ones where it wins, and otherwise zero.
        let wins = -i16::from(other[i] > best[i]);
        chosen[i] = (i16::from(old[i]) & wins) | (chosen[i] & !wins);
        best[i] = best[i].max(other[i]);
    }
}
