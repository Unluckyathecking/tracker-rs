//! Subtracting a background picture.

use super::{BLACK, Clip, Describe, FilterError, Greys, NEUTRAL, Object, Step};
use crate::image::Yuv;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Subtracts one frame of the video from every other, so that whatever has not
/// changed since turns black. Choose a frame without the object in it.
///
/// Tracking: over a plain background it does not move an object. Over a pattern,
/// what was behind the object shows through it, which makes one side count more
/// than the other. The larger or fainter the object, the further that moves its
/// centre: by up to 1.1 pixels for a ball of radius 20 that differs from its
/// background by 80 grey levels, over a pattern of up to 24 either way. If the
/// object is in the background frame, it leaves a hole there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Background {
    /// Number of the frame to subtract, counting from 0.
    pub frame: usize,
    /// Which differences to show. The others turn black.
    pub object: Object,
}

impl Describe for Background {
    fn example(_: Clip) -> Self {
        Self {
            frame: 0,
            object: Object::Light,
        }
    }

    fn prepare(&self, clip: Clip) -> Result<Box<dyn Step>, FilterError> {
        if self.frame >= clip.frames {
            return Err(FilterError::NoBackground);
        }
        Ok(Box::new(*self))
    }
}

impl Step for Background {
    fn needs(&self, index: usize) -> Vec<usize> {
        vec![index, self.frame]
    }

    fn most_needed(&self) -> usize {
        2
    }

    fn fill(&self, from: &[Arc<Yuv>], plane: usize, top: usize, rows: &mut [u8]) {
        let (now, width, _) = from[0].plane(plane);
        let behind = from[1].plane(plane).0;
        let (more, less) = match self.object {
            Object::Light => (now, behind),
            Object::Dark => (behind, now),
        };
        let start = top * width;
        let pairs = more[start..].iter().zip(&less[start..]);
        for (new, (a, b)) in rows.iter_mut().zip(pairs) {
            *new = if plane == 0 {
                BLACK.saturating_add(a.saturating_sub(*b))
            } else {
                (i16::from(NEUTRAL) + i16::from(*a) - i16::from(*b)).clamp(0, 255) as u8
            };
        }
    }

    fn greys(&self, old: Greys) -> Greys {
        Greys {
            low: BLACK,
            high: BLACK.saturating_add(old.high - old.low),
        }
    }

    fn caution(&self, _: Greys) -> Option<&'static str> {
        Some(
            "Subtracting a patterned background can move the centre of an object, by a pixel or more if it is large or faint.",
        )
    }
}
