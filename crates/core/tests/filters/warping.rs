//! Correcting a lens and a tilted view.
//!
//! The pictures here are drawn as a bulging lens or a tilted camera would see
//! them, by formulas of their own. The filter has to give back the plain view.

use crate::tools::{centroid_in, filtered, places};
use std::f64::consts::TAU;
use std::slice::from_ref;
use tracker_core::calibration::{Calibration, CalibrationError, Lens, Scale};
use tracker_core::filters::{Chain, Clip, Filter, FilterError, Resize, Straighten, Unbend};
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
use tracker_core::synth::Noise;

const CLIP: Clip = Clip {
    width: 160,
    height: 120,
    frames: 1,
};
const CENTRE: Point = Point::new(80.0, 60.0);

fn unbend(bulge: f64) -> Filter {
    Filter::Unbend(Unbend { bulge })
}

/// Draw a light, coloured ball on dark grey. `look` says which place in the plain
/// view each place in the picture shows.
fn draw(look: impl Fn(Point) -> Point, ball: Point, radius: f64) -> Yuv {
    const SUB: usize = 8;
    let sample = |k: usize| (k as f64 + 0.5) / SUB as f64;
    let mut data = Vec::new();
    for (width, height, size, behind, change) in [
        (160, 120, 1.0, 60.0, 140.0),
        (80, 60, 2.0, 128.0, -40.0),
        (80, 60, 2.0, 128.0, 40.0),
    ] {
        data.extend((0..width * height).map(|k| {
            let corner = Point::new((k % width) as f64, (k / width) as f64);
            // Only pixels near the edge of the ball need a closer look.
            let edge = look((corner + Point::new(0.5, 0.5)) * size).distance(ball) - radius;
            if edge.abs() > 6.0 {
                return (behind + if edge < 0.0 { change } else { 0.0 }) as u8;
            }
            let hits = (0..SUB * SUB).filter(|s| {
                let p = corner + Point::new(sample(s % SUB), sample(s / SUB));
                look(p * size).distance(ball) < radius
            });
            let part = hits.count() as f64 / (SUB * SUB) as f64;
            (behind + change * part).round() as u8
        }));
    }
    Yuv::new(160, 120, data).unwrap()
}

/// How far a ball is from its true place, going by brightness and by colour.
fn errors(picture: &Yuv, truth: Point, reach: f64) -> [f64; 2] {
    [(0, 60.0), (1, 128.0)]
        .map(|(plane, behind)| centroid_in(picture, plane, behind, truth, reach).distance(truth))
}

/// Where a lens with this bulge shows a place: r_u = r_d / (1 + k r_d^2).
fn see_through_lens(bulge: f64) -> impl Fn(Point) -> Point {
    move |p| {
        let d = p - CENTRE;
        let r = d.length() / 100.0;
        CENTRE + d * (1.0 / (1.0 + bulge * r * r))
    }
}

/// A pinhole camera tilted against the plane. Takes a place in the plane, in
/// pixels of the plain view about its middle, to the picture.
fn tilted(p: Point) -> Point {
    let depth = 1.0 + 0.0020 * p.x - 0.0012 * p.y;
    CENTRE + Point::new(p.x + 0.05 * p.y, p.y) * (1.0 / depth)
}

/// The reverse, worked out by hand from the two equations of `tilted`.
fn untilted(q: Point) -> Point {
    let (u, v) = (q.x - 80.0, q.y - 60.0);
    // y = v D and x = u D - 0.05 y, so D (1 - 0.002 (u - 0.05 v) + 0.0012 v) = 1.
    let depth = 1.0 / (1.0 - 0.0020 * (u - 0.05 * v) + 0.0012 * v);
    Point::new(u * depth - 0.05 * v * depth, v * depth)
}

/// A 100 by 60 rectangle in the plane, as the tilted camera sees it.
fn straighten() -> Straighten {
    let corners = [(-50.0, 30.0), (50.0, 30.0), (50.0, -30.0), (-50.0, -30.0)];
    Straighten {
        corners: corners.map(|(x, y)| tilted(Point::new(x, y))),
        width: 1.0,
        height: 0.6,
    }
}

fn moved(chain: &Chain, p: Point) -> Point {
    chain.to_filtered(p, Cov2::default()).unwrap().0
}

#[test]
fn no_bulge_changes_nothing() {
    let picture = crate::tools::grain(37, 21, 8);
    assert_eq!(filtered(&[unbend(0.0)], from_ref(&picture), 0), picture);
    for (width, height) in [(1, 1), (1, 7), (3, 1)] {
        let tiny = crate::tools::grain(width, height, 9);
        assert_eq!(filtered(&[unbend(0.0)], from_ref(&tiny), 0), tiny);
    }
}

/// Places all over the picture that the camera saw with everything around them.
fn seen(chain: &Chain, around: f64) -> Vec<Point> {
    let mut noise = Noise::new(6);
    let places = (0..400).map(|_| Point::new(160.0 * noise.uniform(), 120.0 * noise.uniform()));
    let inside = |p: Point| (1.0..159.0).contains(&p.x) && (1.0..119.0).contains(&p.y);
    let whole = |place: &Point| {
        (0..32).all(|k| {
            let (sin, cos) = (f64::from(k) * TAU / 32.0).sin_cos();
            let rim = *place + Point::new(cos, sin) * around;
            let old = chain.to_original(rim, Cov2::default());
            inside(rim) && old.is_some_and(|(p, _)| inside(p))
        })
    };
    let places: Vec<Point> = places.filter(whole).collect();
    assert!(places.len() > 40, "only {}", places.len());
    places
}

/// What the filters say of themselves, for a radius of 3 and of 10 or more.
fn limits(radius: f64) -> [f64; 2] {
    if radius < 10.0 {
        [0.07, 0.3]
    } else {
        [0.04, 0.12]
    }
}

/// The worst errors over many balls, by brightness and by colour.
fn worst(filter: &Filter, around: f64, draw: impl Fn(Point) -> Yuv) -> [f64; 2] {
    let chain = Chain::new(from_ref(filter), CLIP).unwrap();
    let places = seen(&chain, around + 3.0);
    places.into_iter().fold([0.0, 0.0], |worst, place| {
        let new = filtered(from_ref(filter), from_ref(&draw(place)), 0);
        let error = errors(&new, place, around);
        [worst[0].max(error[0]), worst[1].max(error[1])]
    })
}

#[test]
fn redrawing_warns_about_small_objects() {
    let count = |filter| Chain::new(&[filter], CLIP).unwrap().cautions().len();
    assert_eq!(count(unbend(0.0)), 0);
    assert_eq!(count(unbend(-0.1)), 1);
    assert_eq!(count(Filter::Straighten(straighten())), 1);
}

#[test]
fn a_ball_seen_through_a_lens_returns_to_its_true_place() {
    for radius in [3.0, 12.0] {
        for bulge in [-0.5, -0.2, 0.2, 0.5] {
            let ball = |place| draw(see_through_lens(bulge), place, radius);
            let worst = worst(&unbend(bulge), radius + 5.0, ball);
            println!("lens, bulge {bulge}, radius {radius}: {worst:.4?} px");
            let limits = limits(radius);
            assert!(worst[0] < limits[0] && worst[1] < limits[1]);
        }
    }
}

#[test]
fn correcting_the_marks_or_the_picture_comes_to_the_same() {
    // The picture of a round thing is not quite centred on the picture of its
    // middle. This is what tracking first and correcting the marks costs, from the
    // geometry alone, for a ball 30 pixels across.
    const STEPS: i32 = 200;
    let clip = Clip {
        width: 1920,
        height: 1080,
        frames: 1,
    };
    let mut worst: f64 = 0.0;
    for bulge in [-0.1, 0.1] {
        let chain = Chain::new(&[unbend(bulge)], clip).unwrap();
        for (x, y) in [
            (960.0, 60.0),
            (300.0, 300.0),
            (1800.0, 900.0),
            (100.0, 1000.0),
        ] {
            let mark = Point::new(x, y);
            let ball = moved(&chain, mark);
            let (mut sum, mut count) = (Point::default(), 0.0);
            for k in 0..STEPS * STEPS {
                let along = |i: i32| 40.0 * (f64::from(i) + 0.5) / f64::from(STEPS) - 20.0;
                let p = mark + Point::new(along(k % STEPS), along(k / STEPS));
                if moved(&chain, p).distance(ball) < 15.0 {
                    sum = sum + p;
                    count += 1.0;
                }
            }
            let centre = moved(&chain, sum * (1.0 / count));
            worst = worst.max(centre.distance(ball));
        }
    }
    println!("correcting marks instead of the picture: {worst:.4} px apart");
    assert!(worst < 0.1, "{worst}");
}

#[test]
fn a_tilted_view_is_straightened() {
    let filter = Filter::Straighten(straighten());
    let chain = Chain::new(from_ref(&filter), CLIP).unwrap();
    // The new picture is the plain view, resized and shifted.
    let at = |x: f64, y: f64| moved(&chain, tilted(Point::new(x, y)));
    let (origin, scale) = (at(0.0, 0.0), at(10.0, 0.0).distance(at(0.0, 0.0)) / 10.0);
    for p in places(20) {
        let ball = p - CENTRE;
        assert!(at(ball.x, ball.y).distance(origin + ball * scale) < 1e-9);
    }
    for radius in [3.0, 10.0] {
        let ball = |place: Point| draw(untilted, (place - origin) * (1.0 / scale), radius);
        let worst = worst(&filter, (radius + 5.0) * scale, ball);
        println!("tilt, radius {radius}, scale {scale:.2}: {worst:.4?} px");
        let limits = limits(radius);
        assert!(worst[0] < limits[0] && worst[1] < limits[1]);
    }
}

#[test]
fn what_was_never_seen_is_black() {
    let white = Yuv::new(160, 120, vec![200; Yuv::byte_len(160, 120)]).unwrap();
    // A positive bulge pulls the corners in.
    let picture = filtered(&[unbend(0.3)], from_ref(&white), 0);
    assert_eq!((picture.data[0], picture.data[160 * 120]), (16, 128));
    // Every pixel is either all there or not there: no grey rim.
    assert!(picture.plane(0).0.iter().all(|v| [16, 200].contains(v)));
}

#[test]
fn places_beyond_the_horizon_have_no_mark() {
    let filter = Filter::Straighten(straighten());
    let chain = Chain::new(from_ref(&filter), CLIP).unwrap();
    // As depth grows without limit, u nears 0.05 v + 1 / 0.002 along v = 0.
    assert!(
        chain
            .to_filtered(Point::new(570.0, 60.0), Cov2::default())
            .is_some()
    );
    assert!(
        chain
            .to_filtered(Point::new(590.0, 60.0), Cov2::default())
            .is_none()
    );
    // A strong bulge folds over far outside the picture.
    let chain = Chain::new(&[unbend(0.5)], CLIP).unwrap();
    assert!(
        chain
            .to_original(Point::new(200.0, 60.0), Cov2::default())
            .is_none()
    );
}

fn calibration(scale: Option<Scale>, bulge: f64) -> Calibration {
    Calibration {
        scale,
        lens: Lens {
            bulge,
            ..Lens::perfect(160, 120)
        },
        origin: Point::new(40.0, 90.0),
        angle: 0.3,
        ..Calibration::pixels(160, 120)
    }
}

fn agree(filters: &[Filter], old: &Calibration) {
    let chain = Chain::new(filters, CLIP).unwrap();
    let after = chain.calibration(old).unwrap().mapping;
    let before = old.mapping().unwrap();
    for p in places(20) {
        let (real, found) = (before.to_world(p), after.to_world(moved(&chain, p)));
        assert!(found.distance(real) < 1e-9, "{found:?} is not {real:?}");
    }
}

#[test]
fn the_lens_is_not_corrected_twice() {
    let line = Scale::Line {
        a: Point::new(20.0, 90.0),
        b: Point::new(120.0, 70.0),
        length: 1.5,
    };
    let old = calibration(Some(line), -0.1);
    agree(&[unbend(-0.1)], &old);
    let chain = Chain::new(&[unbend(-0.1)], CLIP).unwrap();
    // With no lens left to correct, halfway stays halfway.
    let map = chain.calibration(&old).unwrap().mapping;
    let (a, b) = (Point::new(5.0, 5.0), Point::new(155.0, 40.0));
    let halfway = (map.to_world(a) + map.to_world(b)) * 0.5;
    assert!(map.to_world((a + b) * 0.5).distance(halfway) < 1e-9);
    let other = calibration(Some(line), -0.2);
    assert_eq!(chain.calibration(&other), Err(FilterError::LensLost));
}

#[test]
fn a_rectangle_scale_means_the_same_after_straightening() {
    let shape = straighten();
    let scale = Scale::Rectangle {
        corners: shape.corners,
        width: shape.width,
        height: shape.height,
    };
    let filter = Filter::Straighten(shape);
    agree(from_ref(&filter), &calibration(Some(scale), 0.0));
    // Seen through a lens as well, the corners are elsewhere in the video.
    let lens = Chain::new(&[unbend(-0.1)], CLIP).unwrap();
    let bend = |p| lens.to_original(p, Cov2::default()).unwrap().0;
    let bent = Scale::Rectangle {
        corners: shape.corners.map(bend),
        width: shape.width,
        height: shape.height,
    };
    let both = [unbend(-0.1), filter.clone()];
    agree(&both, &calibration(Some(bent), -0.1));
    let chain = Chain::new(&[filter], CLIP).unwrap();
    let bulging = chain.calibration(&calibration(Some(scale), -0.1));
    assert_eq!(bulging, Err(FilterError::LensLost));
}

#[test]
fn impossible_corrections_are_refused() {
    let error = |filter| Chain::new(&[filter], CLIP).err();
    assert!(matches!(
        error(unbend(0.6)),
        Some(FilterError::OutOfRange { .. })
    ));
    let mut crossed = straighten();
    crossed.corners.swap(0, 1);
    let bad = FilterError::Calibration(CalibrationError::BadRectangle);
    assert_eq!(error(Filter::Straighten(crossed)), Some(bad));
    let flat = Straighten {
        height: 0.0,
        ..straighten()
    };
    let bad = FilterError::Calibration(CalibrationError::BadLength);
    assert_eq!(error(Filter::Straighten(flat)), Some(bad));
}

#[test]
fn a_lens_can_be_corrected_after_resizing() {
    // 107 x 80 is not quite two thirds of 160 x 120, so the middle of the lens and
    // the middle of the picture are a fraction of a pixel apart.
    for (width, height) in [(107, 80), (320, 240), (55, 41)] {
        let resize = Filter::Resize(Resize { width, height });
        let chain = Chain::new(&[resize, unbend(-0.1)], CLIP).unwrap();
        let old = calibration(None, -0.1);
        let new = chain.calibration(&old).unwrap().mapping;
        let old = old.mapping().unwrap();
        let shrink = width as f64 / 160.0;
        for p in places(20) {
            let (before, after) = (old.to_world(p), new.to_world(moved(&chain, p)));
            let apart = (after * (1.0 / shrink)).distance(before);
            assert!(apart < 0.05, "{apart}");
        }
    }
}

#[test]
fn too_many_lens_corrections_are_refused() {
    let clip = Clip {
        width: 3840,
        height: 2160,
        frames: 900,
    };
    let error = Chain::new(&vec![unbend(-0.1); 16], clip).err().unwrap();
    assert!(error.to_string().contains("more than 512 MB"), "{error}");
}
