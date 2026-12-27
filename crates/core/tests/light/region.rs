use crate::picture::{SD, draw, grey};
use std::f64::consts::{PI, TAU};
use tracker_core::geom::Point;
use tracker_core::light::{Reading, Region, RegionError, brightness};
use tracker_core::synth::Noise;

fn at(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn circle(x: f64, y: f64, radius: f64) -> Region {
    Region::Circle {
        centre: at(x, y),
        radius,
    }
}

#[test]
fn each_shape_holds_the_right_pixels() {
    let image = draw(120, 90, |_, _| grey(50.0));
    let count = |region: &Region| brightness(&image, SD, region).unwrap().pixels;
    let box_of = |a, b| Region::Rectangle { a, b };
    assert_eq!(count(&box_of(at(10.0, 20.0), at(17.0, 25.0))), 35);
    // Corners the other way round, and edges between pixel centres.
    assert_eq!(count(&box_of(at(17.4, 25.4), at(9.6, 19.6))), 35);
    // Side by side along pixel centres, no pixel is in both.
    let halves = [
        box_of(at(10.5, 20.0), at(13.5, 25.0)),
        box_of(at(13.5, 20.0), at(17.5, 25.0)),
    ];
    assert_eq!(count(&halves[0]) + count(&halves[1]), 35);
    // Pi r squared, give or take the pixels along the edge.
    let round = count(&circle(60.3, 44.8, 30.0)) as f64;
    assert!((round - PI * 900.0).abs() < 40.0, "{round}");
    // A right triangle: rows of 40, 39, ... down to 1 pixels.
    let triangle = Region::Polygon(vec![at(10.0, 10.0), at(50.9, 10.0), at(10.0, 50.9)]);
    assert_eq!(count(&triangle), 40 * 41 / 2);
    // A notch that a box around the shape would wrongly fill.
    let notched = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 20.0),
        (10.0, 10.0),
        (0.0, 20.0),
    ];
    let notched = Region::Polygon(notched.map(|(x, y)| at(x, y)).to_vec());
    let area = count(&notched) as f64;
    assert!((area - 300.0).abs() <= 10.0, "{area}");
}

#[test]
fn an_ellipse_fills_its_box() {
    let image = draw(120, 90, |_, _| grey(50.0));
    let read = |a, b| brightness(&image, SD, &Region::Ellipse { a, b });
    // Pi a b, whichever corners are given.
    let flat = read(at(100.2, 20.1), at(20.2, 60.1)).unwrap().pixels;
    assert!(
        (flat as f64 - PI * 40.0 * 20.0).abs() < 40.0,
        "{flat} pixels"
    );
    let round = read(at(30.3, 14.8), at(90.3, 74.8)).unwrap();
    assert_eq!(Ok(round), brightness(&image, SD, &circle(60.3, 44.8, 30.0)));
    let line = read(at(10.0, 10.0), at(10.0, 40.0));
    assert_eq!(line, Err(RegionError::NoSize));
    let broken = read(at(f64::NAN, 10.0), at(10.0, 40.0));
    assert_eq!(broken, Err(RegionError::NoSize));
}

#[test]
fn black_pixels_are_counted_and_dark_ones_are_not() {
    let image = draw(40, 40, |x, _| grey(if x < 20.0 { 0.0 } else { 4.0 }));
    let (a, b) = (at(15.0, 5.0), at(25.0, 15.0));
    let found = brightness(&image, SD, &Region::Rectangle { a, b }).unwrap();
    assert_eq!((found.pixels, found.black, found.clipped), (100, 50, 0));
}

#[test]
fn mean_and_spread_match_the_formula() {
    // Across a ramp of slope k and width w: mean at the middle, and a standard
    // deviation of k sqrt((w^2 - 1) / 12), from the sum of whole numbers.
    let image = draw(100, 60, |x, _| grey(20.0 + 2.0 * x));
    let region = Region::Rectangle {
        a: at(20.0, 10.0),
        b: at(60.0, 50.0),
    };
    let found = brightness(&image, SD, &region).unwrap();
    assert_eq!(
        (found.pixels, found.clipped, found.cut_off),
        (1600, 0, false)
    );
    assert!((found.mean.overall - 100.0).abs() < 0.1, "{found:?}");
    let truth = 2.0 * ((40.0f64.powi(2) - 1.0) / 12.0).sqrt();
    assert!((found.spread.overall - truth).abs() < 0.05, "{found:?}");
    assert!((found.spread.green - truth).abs() < 0.05, "{found:?}");
}

#[test]
fn a_flickering_lamp_is_followed_from_frame_to_frame() {
    let mut rng = Noise::new(4);
    let region = circle(30.0, 30.0, 12.0);
    let truth = |i: u32| 120.0 + 40.0 * (TAU * f64::from(i) / 12.0).sin();
    for i in 0..24 {
        let image = draw(60, 60, |x, y| {
            let lit = at(x, y).distance(at(30.0, 30.0)) < 15.0;
            let level = if lit { truth(i) } else { 10.0 };
            grey(level + 5.0 * rng.gaussian())
        });
        let found = brightness(&image, SD, &region).unwrap();
        // 5 levels over about 450 pixels, at four standard deviations.
        assert!((found.mean.overall - truth(i)).abs() < 1.0, "{found:?}");
        assert!((found.spread.overall - 5.0).abs() < 0.8, "{found:?}");
    }
}

#[test]
fn overexposed_and_missing_pixels_are_counted() {
    let image = draw(40, 40, |x, _| {
        if x < 20.0 {
            [235.0, 128.0, 128.0]
        } else {
            grey(80.0)
        }
    });
    let read = |region: Region| brightness(&image, SD, &region);
    let found = read(Region::Rectangle {
        a: at(15.0, 5.0),
        b: at(25.0, 15.0),
    });
    assert_eq!(found.unwrap().clipped, 50);
    let Reading {
        pixels, cut_off, ..
    } = read(Region::Rectangle {
        a: at(30.0, -10.0),
        b: at(50.0, 10.0),
    })
    .unwrap();
    assert_eq!((pixels, cut_off), (100, true));
}

#[test]
fn unusable_regions_are_refused() {
    let image = draw(40, 40, |_, _| grey(80.0));
    let read = |region: Region| brightness(&image, SD, &region).unwrap_err();
    for radius in [0.0, -3.0, f64::NAN, f64::INFINITY] {
        assert_eq!(read(circle(20.0, 20.0, radius)), RegionError::NoSize);
    }
    assert_eq!(read(circle(90.0, 20.0, 5.0)), RegionError::Empty);
    assert_eq!(read(circle(20.0, 20.0, 0.3)), RegionError::Empty);
    let two = vec![at(1.0, 1.0), at(9.0, 9.0)];
    assert_eq!(
        read(Region::Polygon(two.clone())),
        RegionError::TooFewCorners
    );
    let broken = [vec![at(f64::NAN, 3.0)], two].concat();
    assert_eq!(read(Region::Polygon(broken)), RegionError::NoSize);
}
