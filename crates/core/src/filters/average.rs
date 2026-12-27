//! Running average and running sum.

use super::{BLACK, Clip, Describe, FilterError, Greys, MOST_FRAMES, NEUTRAL, Step, within};
use crate::image::Yuv;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Combine {
    /// Reduces noise and keeps the brightness.
    Mean,
    /// Adds the light of each frame, for scenes too dark to see.
    Sum,
}

/// Combines each frame with the ones just before it. The first few frames have
/// fewer before them, so they combine fewer.
///
/// Tracking: moves a moving object. An average over `n` frames shows it, smeared
/// out, where it was `(n - 1) / 2` frames ago if its speed is steady. Things that
/// stay still are not moved, unless a sum turns them full white.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Average {
    /// How many frames to combine, counting the one shown, from 2 to 50.
    pub frames: usize,
    pub combine: Combine,
}

impl Describe for Average {
    fn example(_: Clip) -> Self {
        Self {
            frames: 5,
            combine: Combine::Mean,
        }
    }

    fn prepare(&self, _: Clip) -> Result<Box<dyn Step>, FilterError> {
        let what = "The number of frames to combine";
        within(what, self.frames as f64, 2.0, MOST_FRAMES as f64)?;
        Ok(Box::new(*self))
    }
}

impl Step for Average {
    fn needs(&self, index: usize) -> Vec<usize> {
        (index.saturating_sub(self.frames - 1)..=index).collect()
    }

    fn most_needed(&self) -> usize {
        self.frames
    }

    /// It combines fewer then, as at the beginning of a clip.
    fn fill_gaps(&self, from: Vec<Option<Arc<Yuv>>>) -> Option<Vec<Arc<Yuv>>> {
        from.last()?.as_ref()?;
        Some(from.into_iter().flatten().collect())
    }

    fn fill(&self, from: &[Arc<Yuv>], plane: usize, top: usize, rows: &mut [u8]) {
        let width = from[0].plane(plane).1;
        let none = if plane == 0 { BLACK } else { NEUTRAL };
        let mut sums = vec![0u16; width];
        for (y, row) in rows.chunks_exact_mut(width).enumerate() {
            sums.fill(0);
            for picture in from {
                let old = &picture.plane(plane).0[(top + y) * width..];
                for (sum, old) in sums.iter_mut().zip(old) {
                    *sum += u16::from(*old);
                }
            }
            match self.combine {
                Combine::Mean => divide(&sums, from.len(), row),
                Combine::Sum => {
                    // Black and grey add nothing, whatever number stands for them.
                    let extra = (from.len() - 1) as i32 * i32::from(none);
                    for (new, sum) in row.iter_mut().zip(&sums) {
                        *new = (i32::from(*sum) - extra).clamp(0, 255) as u8;
                    }
                }
            }
        }
    }

    fn greys(&self, old: Greys) -> Greys {
        let sum = |grey: u8| {
            let black = i32::from(BLACK);
            let sum = black + self.frames as i32 * (i32::from(grey) - black);
            sum.clamp(0, 255) as u8
        };
        match self.combine {
            Combine::Mean => old,
            Combine::Sum => old.with(sum(old.low)).with(sum(old.high)),
        }
    }

    fn caution(&self, _: Greys) -> Option<&'static str> {
        Some(
            "Combining frames smears a moving object and shows it where it was a little earlier. Track it without this filter.",
        )
    }
}

/// `sums / count`, rounded to nearest. Multiplying by a scaled reciprocal is many
/// times faster than dividing, and exact for sums of up to 50 bytes.
fn divide(sums: &[u16], count: usize, out: &mut [u8]) {
    const SHIFT: u32 = 22;
    let count = count as u32;
    let reciprocal = (1 << SHIFT) / count + 1;
    for (new, sum) in out.iter_mut().zip(sums) {
        *new = (((u32::from(*sum) + count / 2) * reciprocal) >> SHIFT) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_division_is_exact() {
        for count in 1..=MOST_FRAMES {
            let sums: Vec<u16> = (0..=(255 * count) as u16).collect();
            let mut out = vec![0; sums.len()];
            divide(&sums, count, &mut out);
            for (sum, new) in sums.iter().zip(out) {
                let exact = (usize::from(*sum) + count / 2) / count;
                assert_eq!(usize::from(new), exact, "{sum} / {count}");
            }
        }
    }
}
