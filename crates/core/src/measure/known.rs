//! Set the scale and axes from places whose real coordinates are known.
//!
//! Nothing given is changed: each function returns a new calibration. The unit
//! stays as it was, so set it to the unit of the coordinates given. The origin is
//! always placed by this, so a mark made later cannot move it. Axes are
//! taken to be the usual way round, with y a quarter turn anticlockwise from x.

use super::{Ruler, is_in_view, wrapped};
use crate::calibration::{Calibration, CalibrationError, Mapping, Scale};
use crate::geom::{Measured, Point};
use std::f64::consts::SQRT_2;
use thiserror::Error;

/// Points whose clicks leave the scale more uncertain than this are refused.
const VAGUEST: f64 = 0.2;

/// A place in the picture and its real coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Known {
    pub pixel: Point,
    pub world: Point,
}

/// Scale and axes set from known points.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub calibration: Calibration,
    /// How far the x axis is turned anticlockwise from level, in radians.
    ///
    /// Show it. Two points cannot tell that their y coordinates were given as
    /// growing downwards: the axes turn to suit them, and every direction is then
    /// wrong. A tilt nobody expected is the only sign.
    pub tilt: Measured,
    before: Calibration,
    points: [Known; 2],
}

impl Placed {
    /// A ruler that knows the scale, axis direction and origin all hang on the
    /// same two clicks. One made from the calibration alone takes the axes to be
    /// exact.
    pub fn ruler(&self) -> Result<Ruler, KnownError> {
        Ruler::set_by(mapping(&self.calibration)?, 2, |click, by| {
            let mut points = self.points;
            points[click].pixel = points[click].pixel + by;
            mapping(&axes_through(&self.before, points)?)
        })
    }
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum KnownError {
    #[error("The coordinates must be ordinary numbers.")]
    BadNumber,
    #[error("Two points are needed with different real coordinates.")]
    SameCoordinates,
    #[error("The point has the same coordinates as the origin, so it gives no scale.")]
    AtOrigin,
    #[error("The points are too close together in the picture. Choose points further apart.")]
    TooClose,
    #[error("Place the axes first, or give the coordinates of two points.")]
    NoOrigin,
    #[error("Set the scale first. Without it, a real distance cannot be found in the picture.")]
    NoScale,
    #[error(
        "The scale already comes from a rectangle, which also corrects for a tilted camera. \
         Remove the rectangle first if you want to use points instead."
    )]
    RectangleInUse,
    #[error(
        "The scale already comes from marks along a ruler. Remove the marks between its ends \
         first if you want to use points instead."
    )]
    MarksInUse,
    #[error("The point is outside the area that can be measured.")]
    OutOfReach,
    #[error("The origin would be too far outside the picture to place.")]
    OriginOutOfReach,
    #[error(transparent)]
    Calibration(#[from] CalibrationError),
}

/// Set scale, origin and axis direction from two known points.
pub fn from_two_points(
    now: &Calibration,
    first: Known,
    second: Known,
) -> Result<Placed, KnownError> {
    if matches!(now.scale, Some(Scale::Rectangle { .. })) {
        return Err(KnownError::RectangleInUse);
    }
    if !now.marks_between.is_empty() {
        return Err(KnownError::MarksInUse);
    }
    check(first)?;
    check(second)?;
    if first.world == second.world {
        return Err(KnownError::SameCoordinates);
    }
    // Both the share of the scale and the turn, in radians, that two slips give.
    let doubt = now.click_error() * SQRT_2 / first.pixel.distance(second.pixel);
    if doubt > VAGUEST {
        return Err(KnownError::TooClose);
    }
    let points = [first, second];
    let calibration = axes_through(now, points)?;
    Ok(Placed {
        tilt: Measured::new(calibration.angle, doubt),
        calibration,
        before: now.clone(),
        points,
    })
}

fn axes_through(now: &Calibration, [first, second]: [Known; 2]) -> Result<Calibration, KnownError> {
    let real = second.world - first.world;
    let level = Calibration {
        scale: Some(Scale::Line {
            a: first.pixel,
            b: second.pixel,
            length: real.length(),
        }),
        origin: Some(first.pixel),
        angle: 0.0,
        ..now.clone()
    };
    // How far the real direction must turn to lie along the one seen.
    let seen = mapping(&level)?.to_world(second.pixel);
    let angle = wrapped(seen.y.atan2(seen.x) - real.y.atan2(real.x));
    offset_origin(&Calibration { angle, ..level }, first)
}

/// Set scale and axis direction from one known point, keeping the origin. The
/// origin counts as a second known point, so the user has to have placed it: a
/// zero on the first mark is nothing whose coordinates anyone gave.
pub fn from_one_point(now: &Calibration, point: Known) -> Result<Placed, KnownError> {
    if point.world == Point::default() {
        return Err(KnownError::AtOrigin);
    }
    let origin = Known {
        pixel: now.origin.ok_or(KnownError::NoOrigin)?,
        world: Point::default(),
    };
    from_two_points(now, origin, point)
}

/// Move the origin so that a visible point has the given coordinates, keeping
/// the scale and axis direction. For an origin that is hidden or outside the
/// picture.
pub fn offset_origin(now: &Calibration, point: Known) -> Result<Calibration, KnownError> {
    check(point)?;
    if point.world == Point::default() {
        return Ok(Calibration {
            origin: Some(point.pixel),
            ..now.clone()
        });
    }
    if now.scale.is_none() {
        return Err(KnownError::NoScale);
    }
    let here = Calibration {
        origin: Some(point.pixel),
        ..now.clone()
    };
    let from_point = mapping(&here)?;
    if !is_in_view(&from_point, point.pixel) {
        return Err(KnownError::OutOfReach);
    }
    let origin = from_point.to_pixel(point.world * -1.0);
    let found = Calibration {
        origin: Some(origin),
        ..here
    };
    // Far out, a bent lens has no pixel for the place the origin should be.
    if !(origin.is_finite() && agrees(&mapping(&found)?, point)) {
        return Err(KnownError::OriginOutOfReach);
    }
    Ok(found)
}

/// From axes that have been placed.
fn mapping(calibration: &Calibration) -> Result<Mapping, KnownError> {
    let origin = calibration.origin.ok_or(KnownError::NoOrigin)?;
    Ok(calibration.mapping(origin)?)
}

fn check(point: Known) -> Result<(), KnownError> {
    if point.pixel.is_finite() && point.world.is_finite() {
        Ok(())
    } else {
        Err(KnownError::BadNumber)
    }
}

/// Whether a point reads as it should, to a thousandth of a pixel.
fn agrees(mapping: &Mapping, point: Known) -> bool {
    let read = mapping.to_world(point.pixel);
    let beside = mapping.to_world(point.pixel + Point::new(1.0, 0.0));
    read.distance(point.world) < 1e-3 * read.distance(beside)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calibration::Lens;
    use crate::synth::Noise;

    const TILT: f64 = -0.35;

    /// 180 pixels to the metre, on tilted axes whose origin is off the picture.
    fn see(world: Point) -> Point {
        let flat = world.rotated(TILT) * 180.0;
        Point::new(-150.0 + flat.x, 520.0 - flat.y)
    }

    fn known(x: f64, y: f64) -> Known {
        let world = Point::new(x, y);
        Known {
            pixel: see(world),
            world,
        }
    }

    fn close(a: Point, b: Point) {
        assert!(a.distance(b) < 1e-9, "{a:?} is not {b:?}");
    }

    fn plain() -> Calibration {
        Calibration::pixels(1280, 720)
    }

    #[test]
    fn two_points_set_everything() {
        for (a, b) in [
            (known(1.5, 1.0), known(4.0, 2.5)),
            (known(4.0, 2.5), known(1.5, 1.0)),
            (known(2.0, 2.0), known(2.0, 1.0)),
        ] {
            let placed = from_two_points(&plain(), a, b).unwrap();
            assert!((placed.tilt.value - TILT).abs() < 1e-12);
            let found = placed.calibration;
            assert!((found.angle - TILT).abs() < 1e-12);
            close(found.origin.unwrap(), see(Point::default()));
            let elsewhere = Point::new(3.3, -0.7);
            close(mapping(&found).unwrap().to_world(see(elsewhere)), elsewhere);
        }
    }

    #[test]
    fn one_point_keeps_the_origin_or_the_scale() {
        let truth = from_two_points(&plain(), known(1.5, 1.0), known(4.0, 2.5))
            .unwrap()
            .calibration;
        let placed = Calibration {
            origin: truth.origin,
            ..plain()
        };
        let found = from_one_point(&placed, known(2.0, 1.5))
            .unwrap()
            .calibration;
        assert_eq!(found.origin, truth.origin);
        assert!((found.angle - TILT).abs() < 1e-12);
        let mapping = mapping(&found).unwrap();
        close(
            mapping.to_world(see(Point::new(3.0, 0.5))),
            Point::new(3.0, 0.5),
        );

        let astray = Calibration {
            origin: Some(Point::new(77.0, 5.0)),
            ..truth.clone()
        };
        let found = offset_origin(&astray, known(2.0, 1.5)).unwrap();
        close(found.origin.unwrap(), truth.origin.unwrap());
        assert_eq!((found.scale, found.angle), (truth.scale, truth.angle));
    }

    #[test]
    fn a_bent_lens_is_allowed_for_and_its_limit_respected() {
        let bent = Calibration {
            lens: Lens {
                bulge: 0.1,
                ..plain().lens
            },
            ..plain()
        };
        let a = Known {
            pixel: Point::new(300.0, 500.0),
            world: Point::new(0.2, 0.1),
        };
        let b = Known {
            pixel: Point::new(1100.0, 200.0),
            world: Point::new(2.0, 1.4),
        };
        let placed = from_two_points(&bent, a, b).unwrap();
        let mapping = mapping(&placed.calibration).unwrap();
        close(mapping.to_world(a.pixel), a.world);
        close(mapping.to_world(b.pixel), b.world);
        let far = |k: Known| Known {
            world: k.world + Point::new(500.0, 0.0),
            ..k
        };
        assert_eq!(
            from_two_points(&bent, far(a), far(b)),
            Err(KnownError::OriginOutOfReach)
        );
    }

    #[test]
    fn a_rectangle_is_kept_when_only_the_origin_moves() {
        let boxed = Calibration {
            scale: Some(Scale::Rectangle {
                corners: [
                    Point::new(200.0, 600.0),
                    Point::new(900.0, 580.0),
                    Point::new(850.0, 200.0),
                    Point::new(240.0, 180.0),
                ],
                width: 1.4,
                height: 0.8,
            }),
            ..plain()
        };
        let corner = Known {
            pixel: Point::new(900.0, 580.0),
            world: Point::new(3.4, 1.0),
        };
        let mapping = mapping(&offset_origin(&boxed, corner).unwrap()).unwrap();
        close(
            mapping.to_world(Point::new(240.0, 180.0)),
            Point::new(2.0, 1.8),
        );
        assert_eq!(
            from_one_point(
                &Calibration {
                    origin: Some(Point::new(200.0, 600.0)),
                    ..boxed.clone()
                },
                corner
            ),
            Err(KnownError::RectangleInUse)
        );
        // Its sides meet far up the picture, and nothing past there is in view.
        let behind = Known {
            pixel: Point::new(550.0, -4000.0),
            ..corner
        };
        assert_eq!(offset_origin(&boxed, behind), Err(KnownError::OutOfReach));
    }

    #[test]
    fn stated_intervals_hold_the_true_scale_and_direction() {
        const RUNS: u32 = 2000;
        let mut rng = Noise::new(17);
        let mut inside = [0u32; 2];
        for _ in 0..RUNS {
            let mut click = |x, y| {
                let k = known(x, y);
                let error = Point::new(rng.gaussian(), rng.gaussian()) * plain().click_error();
                Known {
                    pixel: k.pixel + error,
                    ..k
                }
            };
            let found = from_two_points(&plain(), click(2.0, 1.0), click(2.6, 1.3)).unwrap();
            let mapping = mapping(&found.calibration).unwrap();
            let metre = mapping
                .to_world(see(Point::new(1.0, 0.0)))
                .distance(mapping.to_world(see(Point::default())));
            let sigma = found.calibration.scale_uncertainty().unwrap();
            inside[0] += u32::from((metre - 1.0).abs() < 1.96 * sigma);
            inside[1] += u32::from((found.tilt.value - TILT).abs() < 1.96 * found.tilt.sigma);
        }
        for (name, n) in ["scale", "direction"].iter().zip(inside) {
            let share = f64::from(n) / f64::from(RUNS);
            println!(
                "PASSMARK coverage of {name} from two points: {:.1} %",
                100.0 * share
            );
            assert!((0.90..=0.98).contains(&share), "{name} {share}");
        }
    }

    #[test]
    fn points_that_settle_nothing_are_refused() {
        let (a, b) = (known(1.0, 1.0), known(2.0, 1.0));
        let try_two = |a, b| from_two_points(&plain(), a, b).unwrap_err();
        let same_world = Known {
            world: a.world,
            ..b
        };
        assert_eq!(try_two(a, same_world), KnownError::SameCoordinates);
        let same_pixel = Known {
            pixel: a.pixel,
            ..b
        };
        assert_eq!(try_two(a, same_pixel), KnownError::TooClose);
        let broken = Known {
            world: Point::new(f64::NAN, 0.0),
            ..b
        };
        assert_eq!(try_two(a, broken), KnownError::BadNumber);
        assert_eq!(offset_origin(&plain(), a), Err(KnownError::NoScale));
        assert_eq!(
            from_one_point(&plain(), known(0.0, 0.0)),
            Err(KnownError::AtOrigin)
        );
        assert_eq!(from_one_point(&plain(), a), Err(KnownError::NoOrigin));
        let here = offset_origin(&plain(), known(0.0, 0.0)).unwrap();
        assert_eq!(here.origin, Some(see(Point::default())));
    }
}
