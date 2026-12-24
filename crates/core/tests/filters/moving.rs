//! Filters that move places, and what they do to marks and the calibration.

use crate::tools::{at, centroid_in, coloured, filtered, grain, places, plain, player};
use std::slice::from_ref;
use tracker_core::calibration::{Calibration, Lens, Scale};
use tracker_core::filters::{
    Average, Chain, Clip, Combine, Deinterlace, Field, Filter, FilterError, Resize, Turn,
};
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
use tracker_core::synth::Scene;

fn turn(mirror: bool, quarters: u8) -> Filter {
    Filter::Turn(Turn { mirror, quarters })
}

fn resize(width: usize, height: usize) -> Filter {
    Filter::Resize(Resize { width, height })
}

fn deinterlace(keep: Field) -> Filter {
    Filter::Deinterlace(Deinterlace { keep })
}

const CLIP: Clip = Clip {
    width: 160,
    height: 120,
    frames: 1,
};

fn moved(chain: &Chain, p: Point) -> Point {
    chain.to_filtered(p, Cov2::default()).unwrap().0
}

/// How far the centre of a ball is from where its mark was carried to, at worst,
/// going by brightness and by colour.
fn worst_error(filter: &Filter, scene: &Scene) -> [f64; 2] {
    let mut worst = [0.0f64; 2];
    for place in places(40) {
        let raw = at(scene, place);
        let mut player = player(from_ref(filter), from_ref(&raw));
        let picture = player
            .picture(0, |_| Ok::<_, FilterError>(raw.clone()))
            .unwrap();
        let expected = moved(player.chain(), place);
        let size = moved(player.chain(), place + Point::new(0.0, 20.0)).distance(expected);
        for (plane, worst) in worst.iter_mut().enumerate() {
            let found = centroid_in(&picture, plane, scene.background[plane], expected, size);
            // A ball that is only lighter or darker has no colour to go by.
            if scene.ball[plane] != scene.background[plane] {
                *worst = worst.max(found.distance(expected));
            }
        }
    }
    worst
}

#[test]
fn a_quarter_turn_puts_the_first_row_down_the_right_side() {
    // 1 2 3      4 1
    // 4 5 6  ->  5 2
    //            6 3
    let mut data = vec![1, 2, 3, 4, 5, 6];
    data.extend([10, 20, 30, 40]);
    let picture = Yuv::new(3, 2, data).unwrap();
    let turned = filtered(&[turn(false, 1)], from_ref(&picture), 0);
    assert_eq!((turned.width, turned.height), (2, 3));
    assert_eq!(turned.data[..6], [4, 1, 5, 2, 6, 3]);
    // Pixels 1 2 4 5 share the first colour, and 3 6 the second.
    assert_eq!(turned.data[6..], [10, 20, 30, 40]);
    let mirrored = filtered(&[turn(true, 0)], from_ref(&picture), 0);
    assert_eq!(mirrored.data[..6], [3, 2, 1, 6, 5, 4]);
    // Now 3 2 share the first colour, and 1 has the second.
    assert_eq!(mirrored.data[6..], [15, 10, 35, 30]);
}

#[test]
fn turning_all_the_way_round_changes_nothing() {
    for (width, height) in [(70, 34), (37, 21), (36, 21), (1, 5)] {
        let picture = grain(width, height, 6);
        let quarter = turn(false, 1);
        let round = vec![quarter; 4];
        let back = filtered(&round, from_ref(&picture), 0);
        assert_eq!(back.plane(0), picture.plane(0));
        let twice = [turn(true, 2), turn(true, 2)];
        let back_again = filtered(&twice, from_ref(&picture), 0);
        assert_eq!(back_again.plane(0), picture.plane(0));
        if width % 2 == 0 && height % 2 == 0 {
            assert_eq!(back, picture);
            assert_eq!(back_again, picture);
        }
    }
}

#[test]
fn the_same_size_is_the_same_picture() {
    let picture = grain(37, 21, 7);
    assert_eq!(filtered(&[resize(37, 21)], from_ref(&picture), 0), picture);
}

#[test]
fn a_plain_picture_stays_plain_at_any_size() {
    let grey = Yuv::new(37, 21, vec![77; Yuv::byte_len(37, 21)]).unwrap();
    for (width, height) in [(1, 1), (5, 40), (36, 20), (111, 63), (200, 3)] {
        let new = filtered(&[resize(width, height)], from_ref(&grey), 0);
        assert!(new.data.iter().all(|v| *v == 77), "{width} x {height}");
    }
}

#[test]
fn shrinking_averages_and_does_not_skip() {
    // Stripes one pixel wide turn to an even grey away from the edges.
    let mut data: Vec<u8> = (0..64 * 8).map(|k| 40 + 100 * (k % 2) as u8).collect();
    data.resize(Yuv::byte_len(64, 8), 128);
    let stripes = Yuv::new(64, 8, data).unwrap();
    let small = filtered(&[resize(16, 2)], from_ref(&stripes), 0);
    assert!(small.data[1..15].iter().all(|v| *v == 90), "{small:?}");
}

#[test]
fn a_ball_goes_where_its_mark_goes() {
    // By brightness and by colour. A turn moves nothing within a pixel, so what is
    // left there comes from drawing the ball in whole greys.
    for (scene, turned, resized) in [
        (plain(true), [0.01, 0.0], [0.03, 0.0]),
        (plain(false), [0.01, 0.0], [0.03, 0.0]),
        (coloured(12.0), [0.01, 0.02], [0.03, 0.06]),
        (coloured(3.0), [0.02, 0.07], [0.07, 0.15]),
    ] {
        let check = |filter, limit: [f64; 2]| {
            let worst = worst_error(&filter, &scene);
            println!("{filter:?}, radius {}: {worst:.4?} px", scene.radius);
            assert!(worst[0] <= limit[0] && worst[1] <= limit[1], "{worst:?}");
        };
        for quarters in 0..4 {
            check(turn(false, quarters), turned);
            check(turn(true, quarters), turned);
        }
        for (width, height) in [(320, 240), (213, 160), (107, 80), (80, 60), (120, 120)] {
            check(resize(width, height), resized);
        }
    }
}

#[test]
fn filters_without_a_caution_leave_a_moving_ball_in_place() {
    let place = |i: usize| Point::new(50.3 + 4.0 * i as f64, 60.6);
    let shown = |scene: &Scene| -> Vec<Yuv> { (0..6).map(|i| at(scene, place(i))).collect() };
    for (radius, limits) in [(12.0, [0.02, 0.06]), (3.0, [0.07, 0.15])] {
        let scene = coloured(radius);
        let empty = Scene {
            radius: 0.0,
            ..scene.clone()
        };
        let (with, without) = (shown(&scene), shown(&empty));
        for filter in Filter::examples(CLIP) {
            let chain = Chain::new(from_ref(&filter), CLIP).unwrap();
            if !chain.cautions().is_empty() {
                continue;
            }
            let mut ball = filtered(from_ref(&filter), &with, 5);
            let behind = filtered(from_ref(&filter), &without, 5);
            for (new, old) in ball.data.iter_mut().zip(&behind.data) {
                *new = new.abs_diff(*old);
            }
            let expected = moved(&chain, place(5));
            for (plane, limit) in limits.into_iter().enumerate() {
                // Greyscale leaves no colour to go by.
                if ball.plane(plane).0.iter().all(|v| *v == 0) {
                    continue;
                }
                let off = centroid_in(&ball, plane, 0.0, expected, radius + 18.0);
                let off = off.distance(expected);
                assert!(off < limit, "{filter:?}, radius {radius}: {off}");
            }
        }
    }
}

#[test]
fn marks_come_back_and_uncertainty_follows() {
    let chain = [turn(true, 1), resize(60, 80), turn(false, 2)];
    let chain = Chain::new(&chain, CLIP).unwrap();
    let cov = Cov2 {
        xx: 0.04,
        xy: 0.01,
        yy: 0.09,
    };
    for p in places(20) {
        let (q, new) = chain.to_filtered(p, cov).unwrap();
        // Half the size, and x and y have changed places.
        assert!((new.xx - 0.0225).abs() < 1e-9 && (new.yy - 0.01).abs() < 1e-9);
        let (back, old) = chain.to_original(q, new).unwrap();
        assert!(back.distance(p) < 1e-9);
        assert!((old.xx - cov.xx).abs() < 1e-9 && (old.xy - cov.xy).abs() < 1e-9);
    }
}

fn calibrations() -> Vec<Calibration> {
    let bulging = Calibration {
        lens: Lens {
            bulge: -0.1,
            ..Lens::perfect(160, 120)
        },
        origin: Point::new(30.0, 100.0),
        angle: 0.4,
        ..Calibration::pixels(160, 120)
    };
    let line = Scale::Line {
        a: Point::new(20.0, 90.0),
        b: Point::new(120.0, 70.0),
        length: 1.5,
    };
    let rectangle = Scale::Rectangle {
        corners: [(20.0, 100.0), (130.0, 90.0), (120.0, 30.0), (30.0, 20.0)]
            .map(|(x, y)| Point::new(x, y)),
        width: 1.2,
        height: 0.8,
    };
    [line, rectangle]
        .map(|scale| Calibration {
            scale: Some(scale),
            ..bulging.clone()
        })
        .to_vec()
}

#[test]
fn a_carried_mark_keeps_its_real_position() {
    for old in calibrations() {
        for (filter, side) in [
            (turn(false, 1), 1.0),
            (turn(false, 2), 1.0),
            (turn(false, 3), 1.0),
            (turn(true, 0), -1.0),
            (turn(true, 1), -1.0),
            (resize(107, 80), 1.0),
            (resize(320, 240), 1.0),
        ] {
            let chain = Chain::new(from_ref(&filter), CLIP).unwrap();
            let new = chain.calibration(&old).unwrap();
            assert_eq!(new.unit, old.unit());
            let (before, after) = (old.mapping().unwrap(), new.mapping);
            for p in places(10) {
                let real = before.to_world(p);
                let found = after.to_world(moved(&chain, p));
                let expected = Point::new(side * real.x, real.y);
                assert!(
                    found.distance(expected) < 1e-9,
                    "{filter:?}: {found:?} is not {expected:?}"
                );
            }
        }
    }
}

#[test]
fn stretching_a_bulging_picture_is_refused() {
    let chain = Chain::new(&[resize(160, 60)], CLIP).unwrap();
    let refused = chain.calibration(&calibrations()[0]);
    assert_eq!(refused, Err(FilterError::LensLost));
    // Without a scale, lengths are in pixels.
    let flat = Calibration::pixels(160, 120);
    assert_eq!(chain.calibration(&flat).unwrap().unit, "px");
}

#[test]
fn impossible_moves_are_refused() {
    for filter in [turn(false, 4), resize(0, 10), resize(10, 20_000)] {
        let error = Chain::new(from_ref(&filter), CLIP).err();
        assert!(matches!(error, Some(FilterError::OutOfRange { .. })));
    }
    let late = [turn(false, 1), deinterlace(Field::Top)];
    let error = Chain::new(&late, CLIP).err();
    assert_eq!(error, Some(FilterError::DeinterlaceLate));
}

fn across(length: f64) -> Calibration {
    let scale = Scale::Line {
        a: Point::new(20.0, 90.0),
        b: Point::new(120.0, 90.0),
        length,
    };
    Calibration {
        scale: Some(scale),
        ..Calibration::pixels(160, 120)
    }
}

#[test]
fn stretching_changes_lengths_and_warns() {
    let chain = |(width, height)| Chain::new(&[resize(width, height)], CLIP).unwrap();
    // The second is as near to the same shape as whole pixels allow.
    for size in [(320, 240), (107, 80)] {
        assert!(chain(size).cautions().is_empty());
    }
    let squashed = chain((160, 60));
    assert!(squashed.cautions()[0].contains("stretches"));
    // One metre is 100 pixels across, so these are 0.4 m apart, one above the other.
    let (low, high) = (Point::new(50.0, 80.0), Point::new(50.0, 40.0));
    let apart = |old: &Calibration| {
        let map = squashed.calibration(old).unwrap().mapping;
        map.to_world(moved(&squashed, high))
            .distance(map.to_world(moved(&squashed, low)))
    };
    assert!((apart(&across(1.0)) - 0.2).abs() < 1e-9);
    // A rectangle fixes the scale both ways, so nothing changes.
    let corners = [(20.0, 100.0), (120.0, 100.0), (120.0, 50.0), (20.0, 50.0)];
    let both_ways = Calibration {
        scale: Some(Scale::Rectangle {
            corners: corners.map(|(x, y)| Point::new(x, y)),
            width: 1.0,
            height: 0.5,
        }),
        ..across(1.0)
    };
    assert!((apart(&both_ways) - 0.4).abs() < 1e-9);
}

#[test]
fn resizing_does_not_change_how_certain_the_scale_is() {
    let old = across(1.0);
    // Half a pixel at each end of 100.
    let expected = 0.5 * 2f64.sqrt() / 100.0;
    for (width, height) in [(640, 480), (40, 30)] {
        let chain = Chain::new(&[resize(width, height)], CLIP).unwrap();
        let new = chain.calibration(&old).unwrap();
        assert!((new.scale_uncertainty - expected).abs() < 1e-12);
    }
}

#[test]
fn enlarging_and_then_averaging_can_take_too_much_memory() {
    let average = Filter::Average(Average {
        frames: 50,
        combine: Combine::Mean,
    });
    let clip = Clip {
        frames: 900,
        ..CLIP
    };
    let error = Chain::new(&[resize(8000, 8000), average], clip)
        .err()
        .unwrap();
    assert!(error.to_string().contains("more than 512 MB"), "{error}");
}
