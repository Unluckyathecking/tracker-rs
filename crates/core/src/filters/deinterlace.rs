//! Removing the combs that older cameras leave on moving things.

use super::{Clip, Describe, FilterError, Greys, Step};
use crate::image::Yuv;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Every other line of an interlaced picture, taken at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Field {
    /// The first line, the third and so on.
    Top,
    /// The second line, the fourth and so on.
    Bottom,
}

/// Older video cameras record the odd lines and the even lines at different
/// moments, so a moving object looks like two combs. This keeps one set where it
/// is and fills the lines between with the average of their neighbours.
///
/// Tracking: use it on interlaced video, where it removes an error of up to half
/// a frame's motion. With half the lines gone, how far up the picture an object is
/// can be out: by 0.1 of a pixel for a ball of radius 12 and by 0.23 for one of
/// radius 3. Going by its colour, which has half the detail, that is 0.3. Sideways
/// it is out by less than 0.1. The lines kept may have been taken half a frame
/// after the stated time. That is the same for every frame, so it does not affect
/// speeds. On other video it only loses detail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deinterlace {
    pub keep: Field,
}

impl Describe for Deinterlace {
    fn example(_: Clip) -> Self {
        Self { keep: Field::Top }
    }

    fn prepare(&self, _: Clip) -> Result<Box<dyn Step>, FilterError> {
        Ok(Box::new(*self))
    }
}

impl Step for Deinterlace {
    fn fill(&self, from: &[Arc<Yuv>], plane: usize, top: usize, rows: &mut [u8]) {
        let (old, width, height) = from[0].plane(plane);
        let line = |y: usize| &old[y * width..][..width];
        let kept = match self.keep {
            Field::Top => 0,
            Field::Bottom => 1,
        };
        for (y, row) in (top..).zip(rows.chunks_exact_mut(width)) {
            let above = y.checked_sub(1);
            let below = Some(y + 1).filter(|y| *y < height);
            // The first or last line may have a neighbour on one side only.
            match (above.or(below), below.or(above)) {
                (Some(a), Some(b)) if y % 2 != kept => {
                    for (new, (a, b)) in row.iter_mut().zip(line(a).iter().zip(line(b))) {
                        *new = (u16::from(*a) + u16::from(*b)).div_ceil(2) as u8;
                    }
                }
                _ => row.copy_from_slice(line(y)),
            }
        }
    }

    fn needs_camera_lines(&self) -> bool {
        true
    }

    fn greys(&self, old: Greys) -> Greys {
        old
    }

    fn caution(&self, _: Greys) -> Option<&'static str> {
        Some(
            "With half the lines gone, how far up the picture an object is can be out by up to about 0.3 of a pixel. On video that is not interlaced, leave this filter out.",
        )
    }
}
