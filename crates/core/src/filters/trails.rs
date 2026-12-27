//! Fading trails.

use super::{
    BLACK, Clip, Describe, FilterError, Greys, MOST_FRAMES, Object, Step, WHITE, first_for_gaps,
    within,
};
use crate::image::Yuv;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Leaves grey images of the object at its places in the frames just before,
/// fading with age.
///
/// Tracking: not for measuring. The object itself is not changed where it stands
/// clear of its trail, but where they overlap its centre is dragged back towards
/// where it came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trails {
    /// How many frames to show at once, counting the current one, from 2 to 50.
    pub frames: usize,
    pub object: Object,
}

impl Describe for Trails {
    fn example(_: Clip) -> Self {
        Self {
            frames: 5,
            object: Object::Light,
        }
    }

    fn prepare(&self, _: Clip) -> Result<Box<dyn Step>, FilterError> {
        let what = "The number of frames in a trail";
        within(what, self.frames as f64, 2.0, MOST_FRAMES as f64)?;
        Ok(Box::new(*self))
    }
}

impl Step for Trails {
    /// The current frame, then older and older ones.
    fn needs(&self, index: usize) -> Vec<usize> {
        let oldest = index.saturating_sub(self.frames - 1);
        (oldest..=index).rev().collect()
    }

    fn most_needed(&self) -> usize {
        self.frames
    }

    fn fill_gaps(&self, from: Vec<Option<Arc<Yuv>>>) -> Option<Vec<Arc<Yuv>>> {
        first_for_gaps(from)
    }

    fn fill(&self, from: &[Arc<Yuv>], plane: usize, top: usize, rows: &mut [u8]) {
        let (now, width, _) = from[0].plane(plane);
        rows.copy_from_slice(&now[top * width..][..rows.len()]);
        if plane > 0 {
            return;
        }
        for (y, row) in rows.chunks_exact_mut(width).enumerate() {
            for (age, picture) in from.iter().enumerate().skip(1) {
                let old = &picture.plane(0).0[(top + y) * width..];
                // Out of 256, falling evenly to nothing at `frames`.
                let left = (256 * (self.frames - age) / self.frames) as u16;
                let faded = |v: u8| ((u16::from(v) * left) >> 8) as u8;
                for (new, old) in row.iter_mut().zip(old) {
                    *new = match self.object {
                        Object::Light => (BLACK + faded(old.saturating_sub(BLACK))).max(*new),
                        Object::Dark => (WHITE - faded(WHITE.saturating_sub(*old))).min(*new),
                    };
                }
            }
        }
    }

    fn greys(&self, old: Greys) -> Greys {
        match self.object {
            Object::Light => old.with(BLACK),
            Object::Dark => old.with(WHITE),
        }
    }

    fn caution(&self, _: Greys) -> Option<&'static str> {
        Some("A trail can be mistaken for the object that left it. Track it without this filter.")
    }
}
