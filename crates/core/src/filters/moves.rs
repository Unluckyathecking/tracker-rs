//! Carrying marks and the calibration along with filters that move places.

use super::{Chain, FilterError};
use crate::calibration::{Calibration, Lens, Mapping, Scale};
use crate::geom::{Cov2, Point};

/// How one filter moves places in the picture.
pub(super) trait Moves {
    /// Where a place in the picture going in ends up. `None` if nowhere.
    fn forward(&self, p: Point) -> Option<Point>;

    /// Where a place in the picture coming out was. `None` if nowhere.
    fn back(&self, p: Point) -> Option<Point>;

    /// The lens that the picture coming out seems taken with. `None` if no
    /// [`Lens`] describes it.
    fn lens(&self, lens: Lens) -> Option<Lens>;
}

/// What a calibration of the video comes to on the filtered picture.
///
/// This is not a [`Calibration`], because that would work out the uncertainty from
/// where the scale is now. Placing the scale was as uncertain as the video it was
/// placed on, and enlarging the picture since has not changed that.
#[derive(Clone, Debug, PartialEq)]
pub struct Carried {
    pub mapping: Mapping,
    /// As from [`Calibration::unit`].
    pub unit: String,
    /// As from [`Calibration::scale_uncertainty`], on the video.
    pub scale_uncertainty: f64,
}

/// These use the same pixel coordinates as marks do. A place can land outside the
/// filtered picture and still be right.
impl Chain {
    /// Where a mark on the video belongs in the filtered picture, with its
    /// uncertainty. `None` if it has no place there, such as beyond the horizon of
    /// a tilted view.
    pub fn to_filtered(&self, p: Point, cov: Cov2) -> Option<(Point, Cov2)> {
        let mut steps = self.stages().iter().filter_map(|s| s.step.moves());
        steps.try_fold((p, cov), |(p, cov), m| carry(p, cov, |p| m.forward(p)))
    }

    /// The reverse of [`Chain::to_filtered`].
    pub fn to_original(&self, p: Point, cov: Cov2) -> Option<(Point, Cov2)> {
        let mut steps = self.stages().iter().rev().filter_map(|s| s.step.moves());
        steps.try_fold((p, cov), |(p, cov), m| carry(p, cov, |p| m.back(p)))
    }

    /// What to use with marks on the filtered picture in place of `calibration`.
    ///
    /// The scale and axes are carried along with the picture, so a carried mark
    /// keeps its position in real units, with four exceptions. After mirroring, left
    /// and right are swapped in real units too. Without a scale, lengths are in
    /// pixels of the filtered picture. A resize that stretches the picture keeps
    /// lengths along a scale line and changes those in other directions, though a
    /// scale rectangle keeps them all. And a filter that corrects the lens or a
    /// tilted view improves on a calibration that did not.
    pub fn calibration(&self, calibration: &Calibration) -> Result<Carried, FilterError> {
        let mut steps = self.stages().iter().filter_map(|s| s.step.moves());
        let carried = steps.try_fold(calibration.clone(), |c, m| carry_calibration(&c, m))?;
        Ok(Carried {
            mapping: carried.mapping()?,
            unit: calibration.unit().to_owned(),
            scale_uncertainty: calibration.scale_uncertainty(),
        })
    }
}

/// Move a point, and its uncertainty by the slopes of the map there.
fn carry(p: Point, cov: Cov2, map: impl Fn(Point) -> Option<Point>) -> Option<(Point, Cov2)> {
    const H: f64 = 0.01;
    let slope = |step: Point| Some((map(p + step)? - map(p - step)?) * (0.5 / H));
    let (dx, dy) = (slope(Point::new(H, 0.0))?, slope(Point::new(0.0, H))?);
    Some((map(p)?, cov.through([[dx.x, dy.x], [dx.y, dy.y]])))
}

fn carry_calibration(old: &Calibration, step: &dyn Moves) -> Result<Calibration, FilterError> {
    let lens = step.lens(old.lens).ok_or(FilterError::LensLost)?;
    let place = |p: Point| step.forward(p).ok_or(FilterError::CalibrationLost);
    let scale = match old.scale {
        None => None,
        Some(Scale::Line { a, b, length }) => Some(Scale::Line {
            a: place(a)?,
            b: place(b)?,
            length,
        }),
        Some(Scale::Rectangle {
            corners: [a, b, c, d],
            width,
            height,
        }) => Some(Scale::Rectangle {
            corners: anticlockwise([place(a)?, place(b)?, place(c)?, place(d)?]),
            width,
            height,
        }),
    };
    let level = Calibration {
        lens,
        scale,
        origin: place(old.origin)?,
        angle: 0.0,
        unit: old.unit.clone(),
    };
    // Turn the new axes until the old y axis is upright in them. Using y keeps up
    // as up when left and right are swapped.
    let map = old.mapping()?;
    let near = map.to_world(old.origin - Point::new(0.0, 10.0)).length();
    let up = place(map.to_pixel(Point::new(0.0, near)))?;
    let up = level.mapping()?.to_world(up);
    Ok(Calibration {
        angle: (-up.x).atan2(up.y),
        ..level
    })
}

/// Mirroring makes corners run clockwise. Start from the other bottom corner to
/// put that right.
fn anticlockwise([a, b, c, d]: [Point; 4]) -> [Point; 4] {
    let (u, v) = (c - a, d - b);
    // Twice the area, which is negative going round anticlockwise as y is down.
    if u.x * v.y - u.y * v.x > 0.0 {
        [b, a, d, c]
    } else {
        [a, b, c, d]
    }
}
