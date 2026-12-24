//! Filters that change one picture without moving anything in it.

use crate::tools::{
    at, centroid, centroid_in, clip_of, coloured, filtered, grain, patterned, places, plain,
};
use std::slice::from_ref;
use tracker_core::filters::{
    Chain, Deinterlace, Field, Filter, Greyscale, Levels, Negative, Shades,
};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;

fn levels(brightness: f64, contrast: f64) -> Filter {
    Filter::Levels(Levels {
        brightness,
        contrast,
    })
}

fn shades(shadows: f64, highlights: f64) -> Filter {
    Filter::Shades(Shades {
        shadows,
        highlights,
    })
}

fn deinterlace(keep: Field) -> Filter {
    Filter::Deinterlace(Deinterlace { keep })
}

/// What a filter turns each brightness into.
fn curve(filter: Filter) -> Vec<u8> {
    let mut data: Vec<u8> = (0..=255).collect();
    data.resize(Yuv::byte_len(256, 1), 128);
    let ramp = Yuv::new(256, 1, data).unwrap();
    filtered(&[filter], &[ramp], 0).data[..256].to_vec()
}

#[test]
fn neutral_settings_change_nothing() {
    let picture = grain(33, 17, 3);
    for filter in [levels(0.0, 1.0), shades(0.0, 0.0)] {
        assert_eq!(filtered(&[filter], from_ref(&picture), 0), picture);
    }
}

#[test]
fn brightness_adds_and_contrast_multiplies() {
    let brighter = curve(levels(30.0, 1.0));
    assert_eq!((brighter[100], brighter[250]), (130, 255));
    let stronger = curve(levels(0.0, 2.0));
    assert_eq!(stronger[150] - stronger[110], 80);
    // The middle of the range video uses, 16 to 235, stays put.
    assert!(stronger[125].abs_diff(125) <= 1);
}

#[test]
fn a_negative_swaps_black_and_white_and_keeps_greys_grey() {
    let swapped = curve(Filter::Negative(Negative {}));
    assert_eq!((swapped[16], swapped[235]), (235, 16));
    let grey = Yuv::new(2, 2, vec![90, 90, 90, 90, 128, 100]).unwrap();
    let twice = [Filter::Negative(Negative {}), Filter::Negative(Negative {})];
    let once = filtered(&twice[..1], from_ref(&grey), 0);
    assert_eq!(once.data[4..], [128, 156]);
    assert_eq!(filtered(&twice, from_ref(&grey), 0), grey);
}

#[test]
fn greyscale_keeps_brightness_and_drops_colour() {
    let picture = grain(33, 17, 4);
    let grey = filtered(&[Filter::Greyscale(Greyscale {})], from_ref(&picture), 0);
    assert_eq!(grey.plane(0), picture.plane(0));
    for plane in [1, 2] {
        assert!(grey.plane(plane).0.iter().all(|v| *v == 128));
    }
}

#[test]
fn shades_never_put_a_darker_grey_above_a_lighter_one() {
    for (s, h) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
        let curve = curve(shades(s, h));
        assert!(curve.is_sorted(), "{s} {h}");
        assert_eq!((curve[16], curve[235]), (16, 235));
    }
    let lifted = curve(shades(1.0, 0.0));
    assert!(lifted[90] > 120 && lifted[220] <= 223);
}

#[test]
fn an_object_stays_where_it_was() {
    let filters = [
        levels(20.0, 1.2),
        levels(-20.0, 0.6),
        Filter::Greyscale(Greyscale {}),
        Filter::Negative(Negative {}),
        shades(0.8, -0.8),
        shades(-0.8, 0.8),
    ];
    for scene in [plain(true), plain(false)] {
        for filter in &filters {
            for place in places(20) {
                let raw = at(&scene, place);
                let new = filtered(from_ref(filter), from_ref(&raw), 0);
                let centre = |p: &Yuv| centroid(p, f64::from(p.data[0]), place, 20.0);
                let moved = centre(&new).distance(centre(&raw));
                assert!(moved < 0.02, "{filter:?} moved it {moved} px");
            }
        }
    }
}

/// How far a filter moves the centre of what a ball changes in a patterned
/// picture, at worst. That is the picture with the ball less the one without.
fn worst_over_patterns(filter: &Filter) -> f64 {
    let mut worst: f64 = 0.0;
    for (scene, empty) in patterned() {
        for place in places(15) {
            let centre = |picture: &Yuv, behind: &Yuv| {
                let mut difference = picture.clone();
                for (d, b) in difference.data.iter_mut().zip(&behind.data) {
                    *d = d.abs_diff(*b);
                }
                centroid(&difference, 0.0, place, scene.radius + 8.0)
            };
            let (with, without) = (at(&scene, place), at(&empty, place));
            let raw = centre(&with, &without);
            let [with, without] =
                [with, without].map(|p| filtered(from_ref(filter), from_ref(&p), 0));
            worst = worst.max(centre(&with, &without).distance(raw));
        }
    }
    worst
}

fn cautions(filter: &Filter) -> usize {
    let clip = clip_of(&[grain(8, 8, 1)]);
    Chain::new(from_ref(filter), clip).unwrap().cautions().len()
}

#[test]
fn uneven_changes_of_grey_over_a_pattern_stay_within_the_stated_amount() {
    for (s, h) in [
        (1.0, -1.0),
        (-1.0, 1.0),
        (1.0, 0.0),
        (0.0, 1.0),
        (-1.0, -1.0),
    ] {
        let filter = shades(s, h);
        let worst = worst_over_patterns(&filter);
        println!("shades {s} {h}: {worst:.3} px");
        assert!(worst < 0.7, "{worst}");
        assert_eq!(cautions(&filter), 1);
    }
    assert_eq!(cautions(&shades(0.0, 0.0)), 0);
}

#[test]
fn levels_warn_exactly_when_they_can_cut_off_detail() {
    // Straight-line changes that cut nothing off move nothing.
    for (brightness, contrast, limit) in [
        (0.0, 1.0, 0.05),
        (15.0, 1.0, 0.05),
        (0.0, 0.5, 0.05),
        (0.0, 1.1, 0.05),
        // Rounding to only 22 greys costs a little more.
        (0.0, 0.1, 0.06),
    ] {
        let filter = levels(brightness, contrast);
        let worst = worst_over_patterns(&filter);
        println!("levels {brightness} {contrast}: {worst:.3} px");
        assert!(worst < limit, "{worst}");
        assert_eq!(cautions(&filter), 0);
    }
    for (brightness, contrast) in [
        (0.0, 2.0),
        (0.0, 3.0),
        (60.0, 1.5),
        (-60.0, 1.5),
        (100.0, 1.0),
    ] {
        let filter = levels(brightness, contrast);
        println!(
            "levels {brightness} {contrast}: {:.3} px",
            worst_over_patterns(&filter)
        );
        assert_eq!(cautions(&filter), 1);
    }
}

#[test]
fn too_little_contrast_warns() {
    let count = |filters: &[Filter]| {
        let clip = clip_of(&[grain(8, 8, 1)]);
        Chain::new(filters, clip).unwrap().cautions().len()
    };
    let weak = levels(0.0, 0.3);
    assert_eq!(count(from_ref(&weak)), 0);
    assert_eq!(count(&[weak.clone(), weak]), 1);
}

#[test]
fn a_coloured_object_stays_where_it_was() {
    let scene = coloured(12.0);
    for filter in [
        levels(20.0, 1.2),
        Filter::Negative(Negative {}),
        shades(0.8, -0.8),
    ] {
        for place in places(20) {
            let raw = at(&scene, place);
            let new = filtered(from_ref(&filter), from_ref(&raw), 0);
            for plane in [1, 2] {
                let centre = |p: &Yuv| centroid_in(p, plane, 128.0, place, 20.0);
                let moved = centre(&new).distance(centre(&raw));
                assert!(moved < 0.02, "{filter:?} moved it {moved} px");
            }
        }
    }
}

#[test]
fn deinterlacing_shows_one_moment() {
    // By brightness and by colour. Taking every other line of a sharp-edged disc is
    // a coarse sum over its height, so that is the less exact direction.
    for (radius, height) in [(3.0, 0.23), (5.0, 0.2), (12.0, 0.1), (20.0, 0.1)] {
        let scene = coloured(radius);
        let mut worst = [Point::default(); 2];
        for place in places(40) {
            let later = place + Point::new(9.0, 0.0);
            let mixed = interlaced(&at(&scene, place), &at(&scene, later));
            for (keep, truth) in [(Field::Top, place), (Field::Bottom, later)] {
                let picture = filtered(&[deinterlace(keep)], from_ref(&mixed), 0);
                for (plane, worst) in worst.iter_mut().enumerate() {
                    let behind = [60.0, 128.0][plane];
                    let found = centroid_in(&picture, plane, behind, truth, radius + 13.0);
                    let error = found - truth;
                    *worst = Point::new(worst.x.max(error.x.abs()), worst.y.max(error.y.abs()));
                }
            }
        }
        println!("deinterlacing, radius {radius}: brightness and colour out by {worst:.3?} px");
        assert!(worst[0].x < 0.03 && worst[0].y < height);
        assert!(worst[1].x < 0.1 && worst[1].y < 0.3);
    }
}

/// The odd lines of one picture and the even lines of another.
fn interlaced(first: &Yuv, second: &Yuv) -> Yuv {
    let mut data = Vec::new();
    for plane in 0..3 {
        let (width, height) = (first.plane(plane).1, first.plane(plane).2);
        for y in 0..height {
            let from = if y % 2 == 0 { first } else { second };
            data.extend(&from.plane(plane).0[y * width..][..width]);
        }
    }
    Yuv::new(first.width, first.height, data).unwrap()
}

#[test]
fn deinterlacing_fills_lines_from_those_either_side() {
    let mut data = vec![10, 20, 30, 40, 50];
    data.extend([1, 2, 3, 4, 5, 6]);
    let picture = Yuv::new(1, 5, data).unwrap();
    let keep = |field| filtered(&[deinterlace(field)], from_ref(&picture), 0).data;
    assert_eq!(keep(Field::Top), [10, 20, 30, 40, 50, 1, 2, 3, 4, 5, 6]);
    assert_eq!(keep(Field::Bottom), [20, 20, 30, 40, 40, 2, 2, 2, 5, 5, 5]);
}
