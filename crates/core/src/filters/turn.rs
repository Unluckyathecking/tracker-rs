//! Quarter turns and mirroring.

use super::{Clip, Describe, FilterError, Greys, Moves, Step, within};
use crate::calibration::Lens;
use crate::geom::Point;
use crate::image::Yuv;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Swaps left and right if asked, then turns the picture by quarter turns.
///
/// Tracking: does not affect it. Every pixel is kept as it was, only somewhere
/// else. Mirroring swaps left and right in the results as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    pub mirror: bool,
    /// Quarter turns clockwise, from 0 to 3.
    pub quarters: u8,
}

struct Turned {
    turn: Turn,
    /// Size of the picture going in.
    size: (f64, f64),
}

impl Describe for Turn {
    fn example(_: Clip) -> Self {
        Self {
            mirror: true,
            quarters: 1,
        }
    }

    fn prepare(&self, clip: Clip) -> Result<Box<dyn Step>, FilterError> {
        within("Quarter turns", f64::from(self.quarters), 0.0, 3.0)?;
        Ok(Box::new(Turned {
            turn: *self,
            size: (clip.width as f64, clip.height as f64),
        }))
    }
}

impl Turn {
    fn forward(self, p: Point, (width, height): (f64, f64)) -> Point {
        let x = if self.mirror { width - p.x } else { p.x };
        match self.quarters {
            0 => Point::new(x, p.y),
            1 => Point::new(height - p.y, x),
            2 => Point::new(width - x, height - p.y),
            _ => Point::new(p.y, width - x),
        }
    }

    fn back(self, p: Point, (width, height): (f64, f64)) -> Point {
        let (x, y) = match self.quarters {
            0 => (p.x, p.y),
            1 => (p.y, height - p.x),
            2 => (width - p.x, height - p.y),
            _ => (width - p.y, p.x),
        };
        Point::new(if self.mirror { width - x } else { x }, y)
    }

    /// Where the values of a turned plane are in the old one, which has this size.
    fn source(self, width: usize, height: usize) -> Source {
        let size = (width as f64, height as f64);
        let index = |x: f64, y: f64| {
            let p = self.back(Point::new(x + 0.5, y + 0.5), size);
            p.y.floor() as isize * width as isize + p.x.floor() as isize
        };
        let first = index(0.0, 0.0);
        Source {
            first,
            right: index(1.0, 0.0) - first,
            down: index(0.0, 1.0) - first,
        }
    }
}

/// Index of the first value, and the steps from one to the next.
struct Source {
    first: isize,
    right: isize,
    down: isize,
}

impl Source {
    fn index(&self, x: usize, y: usize) -> usize {
        (self.first + self.right * x as isize + self.down * y as isize) as usize
    }

    /// Small squares at a time, because a column of the old picture is spread far
    /// apart in memory.
    fn copy(&self, old: &[u8], width: usize, top: usize, rows: &mut [u8]) {
        const SIDE: usize = 32;
        for (band, rows) in rows.chunks_mut(SIDE * width).enumerate() {
            for left in (0..width).step_by(SIDE) {
                for (y, row) in (top + band * SIDE..).zip(rows.chunks_exact_mut(width)) {
                    let right = (left + SIDE).min(width);
                    for (x, new) in (left..right).zip(&mut row[left..right]) {
                        *new = old[self.index(x, y)];
                    }
                }
            }
        }
    }
}

impl Step for Turned {
    fn output(&self, clip: Clip) -> Clip {
        if self.turn.quarters.is_multiple_of(2) {
            return clip;
        }
        Clip {
            width: clip.height,
            height: clip.width,
            ..clip
        }
    }

    fn fill(&self, from: &[Arc<Yuv>], plane: usize, top: usize, rows: &mut [u8]) {
        let picture = &from[0];
        let (old, width, height) = picture.plane(plane);
        let sideways = !self.turn.quarters.is_multiple_of(2);
        let across = if sideways { height } else { width };
        let even = picture.width.is_multiple_of(2) && picture.height.is_multiple_of(2);
        if plane == 0 || even {
            let source = self.turn.source(width, height);
            return source.copy(old, across, top, rows);
        }
        // With an odd side, the pairs of pixels that share a colour are not the
        // same pairs after turning. Average over the pixels that now share one.
        let source = self.turn.source(picture.width, picture.height);
        let full = if sideways {
            (picture.height, picture.width)
        } else {
            (picture.width, picture.height)
        };
        for (y, row) in (top..).zip(rows.chunks_exact_mut(across)) {
            for (x, new) in row.iter_mut().enumerate() {
                let mut sum = 2;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let pixel =
                        source.index((2 * x + dx).min(full.0 - 1), (2 * y + dy).min(full.1 - 1));
                    let (px, py) = (pixel % picture.width, pixel / picture.width);
                    sum += u16::from(old[py / 2 * width + px / 2]);
                }
                *new = (sum / 4) as u8;
            }
        }
    }

    fn greys(&self, old: Greys) -> Greys {
        old
    }

    fn caution(&self, _: Greys) -> Option<&'static str> {
        None
    }

    fn moves(&self) -> Option<&dyn Moves> {
        Some(self)
    }
}

impl Moves for Turned {
    fn forward(&self, p: Point) -> Option<Point> {
        Some(self.turn.forward(p, self.size))
    }

    fn back(&self, p: Point) -> Option<Point> {
        Some(self.turn.back(p, self.size))
    }

    fn lens(&self, lens: Lens) -> Option<Lens> {
        Some(Lens {
            centre: self.turn.forward(lens.centre, self.size),
            ..lens
        })
    }
}
