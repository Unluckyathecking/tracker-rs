//! Correcting a bulging lens.

use super::warp::{SMALL, Warp};
use super::{BLACK, Clip, Describe, FilterError, Greys, Moves, Step, within};
use crate::calibration::{Calibration, Lens, Mapping};
use crate::geom::Point;
use crate::image::Yuv;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Redraws the picture as a lens without bulge would show it, so that straight
/// edges look straight. The middle and the size of the picture stay as they were,
/// so the corners can fall outside it, or leave black where nothing was seen.
///
/// Tracking: moves an object to its corrected place, which is the point of it. The
/// redrawing itself adds up to 0.04 of a pixel for a ball of radius 10 or more, and
/// 0.07 for one of radius 3. Going by its colour, which has half the detail, that
/// is 0.12 and 0.3. Correcting the lens in the calibration instead moves only the
/// marks, and takes no time. The two agree to about 0.1 of a pixel for a ball 30
/// pixels across at 1920 x 1080 with a bulge of 0.1, and less well for a stronger
/// bulge or a larger ball, because the middle of a bent picture of a ball is not
/// quite the picture of its middle. Do one or the other;
/// [`super::Chain::calibration`] sees to that.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unbend {
    /// As in [`Lens::bulge`], from -0.5 to 0.5.
    pub bulge: f64,
}

struct Unbent {
    lens: Lens,
    /// Lengths in pixels from the middle, with y up.
    map: Mapping,
    clip: Clip,
    warp: Warp,
}

impl Describe for Unbend {
    fn example(_: Clip) -> Self {
        Self { bulge: -0.1 }
    }

    fn table_bytes(&self, clip: Clip) -> f64 {
        Warp::bytes(clip)
    }

    fn prepare(&self, clip: Clip) -> Result<Box<dyn Step>, FilterError> {
        within("The lens bulge", self.bulge, -0.5, 0.5)?;
        let straight = Lens::perfect(clip.width, clip.height);
        let lens = Lens {
            bulge: self.bulge,
            ..straight
        };
        let map = Calibration {
            lens,
            origin: lens.centre,
            ..Calibration::pixels(clip.width, clip.height)
        }
        .mapping()?;
        let warp = Warp::new(clip, |p| back(&map, lens.centre, p));
        Ok(Box::new(Unbent {
            lens,
            map,
            clip,
            warp,
        }))
    }
}

/// Near enough to be the same place, in pixels.
const SAME: f64 = 1e-6;

fn flip(p: Point) -> Point {
    Point::new(p.x, -p.y)
}

fn straightened(map: &Mapping, centre: Point, p: Point) -> Point {
    centre + flip(map.to_world(p))
}

fn bent(map: &Mapping, centre: Point, p: Point) -> Point {
    map.to_pixel(flip(p - centre))
}

/// Far enough out, a bulge folds back on itself and two places become one. Going
/// there and back shows it.
fn back(map: &Mapping, centre: Point, p: Point) -> Option<Point> {
    let old = bent(map, centre, p);
    (straightened(map, centre, old).distance(p) < SAME).then_some(old)
}

impl Step for Unbent {
    fn fill(&self, from: &[Arc<Yuv>], plane: usize, top: usize, rows: &mut [u8]) {
        self.warp.fill(&from[0], plane, top, rows);
    }

    /// Places never seen are black.
    fn greys(&self, old: Greys) -> Greys {
        old.with(BLACK)
    }

    fn caution(&self, _: Greys) -> Option<&'static str> {
        (self.lens.bulge != 0.0).then_some(SMALL)
    }

    fn moves(&self) -> Option<&dyn Moves> {
        Some(self)
    }
}

impl Moves for Unbent {
    fn forward(&self, p: Point) -> Option<Point> {
        let new = straightened(&self.map, self.lens.centre, p);
        (bent(&self.map, self.lens.centre, new).distance(p) < SAME).then_some(new)
    }

    fn back(&self, p: Point) -> Option<Point> {
        back(&self.map, self.lens.centre, p)
    }

    /// The bulge is gone. If the calibration was correcting a different one, there
    /// is no telling which is right.
    fn lens(&self, lens: Lens) -> Option<Lens> {
        // An earlier resize rounds to whole pixels, so the middle and the size of the
        // same lens can be a fraction of a pixel off.
        let off = lens.centre.distance(self.lens.centre);
        let near = off.max((lens.half_diagonal - self.lens.half_diagonal).abs()) < 1.0;
        let same = lens.bulge == self.lens.bulge && near;
        (lens.bulge == 0.0 || same).then(|| Lens::perfect(self.clip.width, self.clip.height))
    }
}
