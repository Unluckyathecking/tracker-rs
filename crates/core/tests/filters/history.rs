//! Filters that use other frames.

use crate::tools::{
    at, centroid, clip_of, filtered, from, grain, patterned, places, plain, player,
};
use std::f64::consts::PI;
use std::sync::Arc;
use tracker_core::filters::{
    Average, Background, Chain, Clip, Combine, Filter, FilterError, Made, Object, Strobe, Trails,
};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::Scene;

fn background(frame: usize, object: Object) -> Filter {
    Filter::Background(Background { frame, object })
}

fn average(frames: usize, combine: Combine) -> Filter {
    Filter::Average(Average { frames, combine })
}

fn trails(frames: usize, object: Object) -> Filter {
    Filter::Trails(Trails { frames, object })
}

fn strobe(every: usize, flashes: usize, object: Object) -> Filter {
    Filter::Strobe(Strobe {
        every,
        flashes,
        object,
    })
}

const BOTH: [Object; 2] = [Object::Light, Object::Dark];

fn is_light(object: Object) -> bool {
    object == Object::Light
}

/// Pictures of one grey and one colour each.
fn flat(values: &[(u8, u8)]) -> Vec<Yuv> {
    let picture = |(grey, colour)| {
        let mut data = vec![grey; 4];
        data.extend([colour; 2]);
        Yuv::new(2, 2, data).unwrap()
    };
    values.iter().copied().map(picture).collect()
}

#[test]
fn any_order_gives_the_same_pictures() {
    let pictures: Vec<Yuv> = (0..24).map(|i| grain(21, 13, i)).collect();
    let chains = [
        vec![average(4, Combine::Mean), background(17, Object::Dark)],
        vec![background(17, Object::Light), average(4, Combine::Sum)],
        vec![
            trails(5, Object::Light),
            strobe(6, 3, Object::Dark),
            average(3, Combine::Mean),
        ],
    ];
    for chain in &chains {
        let mut forwards = player(chain, &pictures);
        let played: Vec<Yuv> = (0..24)
            .map(|i| {
                let picture = forwards.picture(i, |i| from(&pictures, i)).unwrap();
                picture.as_ref().clone()
            })
            .collect();
        let mut jumping = player(chain, &pictures);
        // Every frame once, by steps of 7, which has no factor in common with 24.
        for i in (0..24).map(|n| (n * 7 + 5) % 24) {
            let jumped = jumping.picture(i, |i| from(&pictures, i)).unwrap();
            assert_eq!(*jumped, played[i], "frame {i} of {chain:?}");
            assert_eq!(filtered(chain, &pictures, i), played[i]);
        }
    }
}

#[test]
fn playing_forwards_reads_each_frame_once() {
    let pictures: Vec<Yuv> = (0..20).map(|i| grain(8, 8, i)).collect();
    let chain = [
        average(4, Combine::Mean),
        trails(5, Object::Light),
        background(9, Object::Light),
    ];
    let mut player = player(&chain, &pictures);
    let mut reads = Vec::new();
    for index in 10..20 {
        let picture = player.picture(index, |i| {
            reads.push(i);
            from(&pictures, i)
        });
        assert!(picture.is_ok());
    }
    // Background frame 9 reaches back 3 + 4 frames.
    assert_eq!(reads, (2..20).collect::<Vec<_>>());
}

#[test]
fn a_failed_read_is_passed_on_and_can_be_tried_again() {
    let pictures: Vec<Yuv> = (0..6).map(|i| grain(8, 8, i)).collect();
    let chain = [average(4, Combine::Mean)];
    let mut player = player(&chain, &pictures);
    let broken = player.picture(5, |i| {
        if i == 4 {
            return Err(FilterError::NoPictures);
        }
        from(&pictures, i)
    });
    assert_eq!(broken, Err(FilterError::NoPictures));
    let good = player.picture(5, |i| from(&pictures, i)).unwrap();
    assert_eq!(*good, filtered(&chain, &pictures, 5));
}

#[test]
fn averages_and_sums_match_sums_by_hand() {
    let pictures = flat(&[(20, 128), (30, 130), (41, 120), (200, 128)]);
    let grey = |filter: Filter, index| {
        let picture = filtered(&[filter], &pictures, index);
        (picture.data[0], picture.data[4])
    };
    assert_eq!(grey(average(3, Combine::Mean), 2), (30, 126));
    // Only two frames exist by frame 1.
    assert_eq!(grey(average(3, Combine::Mean), 1), (25, 129));
    // Black is 16 and adds nothing: 16 + 4 + 14 + 25. Grey is 128 in the same way.
    assert_eq!(grey(average(3, Combine::Sum), 2), (59, 122));
    assert_eq!(grey(average(3, Combine::Sum), 3), (239, 122));
}

#[test]
fn an_average_shows_where_the_object_was_earlier() {
    let scene = plain(true);
    let step = Point::new(3.3, -1.7);
    let place = |i: usize| Point::new(50.0, 70.0) + step * i as f64;
    let pictures: Vec<Yuv> = (0..8).map(|i| at(&scene, place(i))).collect();
    for frames in [2, 3, 6] {
        let picture = filtered(&[average(frames, Combine::Mean)], &pictures, 7);
        let late = step * ((frames - 1) as f64 / 2.0);
        let expected = place(7) - late;
        let found = centroid(&picture, 60.0, expected, 40.0);
        assert!(found.distance(expected) < 0.05, "{found:?} {expected:?}");
    }
    // Something still stays put.
    let still = vec![at(&scene, place(3)); 5];
    let picture = filtered(&[average(5, Combine::Mean)], &still, 4);
    assert_eq!(picture, still[0]);
}

#[test]
fn an_average_of_four_halves_the_noise() {
    let scene = Scene {
        radius: 0.0,
        noise: 6.0,
        ..plain(true)
    };
    let pose = tracker_core::synth::Pose {
        centre: Point::new(80.0, 60.0),
        angle: 0.0,
    };
    let pictures: Vec<Yuv> = (0..4).map(|i| scene.render(pose, i)).collect();
    let spread = |picture: &Yuv| {
        let luma = picture.plane(0).0;
        let square = |v: &u8| (f64::from(*v) - 60.0).powi(2);
        (luma.iter().map(square).sum::<f64>() / luma.len() as f64).sqrt()
    };
    let averaged = filtered(&[average(4, Combine::Mean)], &pictures, 3);
    let ratio = spread(&averaged) / spread(&pictures[3]);
    assert!((ratio - 0.5).abs() < 0.02, "{ratio}");
}

#[test]
fn subtracting_a_plain_background_leaves_the_object_in_place() {
    for object in BOTH {
        let scene = plain(is_light(object));
        for place in places(20) {
            let empty = at(&scene, Point::new(-50.0, -50.0));
            let pictures = [at(&scene, place), empty];
            let picture = filtered(&[background(1, object)], &pictures, 0);
            assert_eq!(picture.data[0], 16);
            let raw = centroid(&pictures[0], f64::from(pictures[1].data[0]), place, 20.0);
            let found = centroid(&picture, 16.0, place, 20.0);
            assert!(found.distance(raw) < 1e-9);
            assert!(found.distance(place) < 0.02);
        }
    }
}

#[test]
fn subtracting_a_pattern_moves_the_object_within_the_stated_amount() {
    let mut worst: f64 = 0.0;
    for (scene, empty) in patterned() {
        let (ball, behind) = (scene.ball[0], scene.background[0]);
        let (contrast, radius) = ((ball - behind).abs(), scene.radius);
        let object = if ball > behind {
            Object::Light
        } else {
            Object::Dark
        };
        for place in places(30) {
            let pictures = [at(&scene, place), at(&empty, place)];
            let luma = pictures[1].plane(0).0.iter();
            let strength = luma.fold(0.0, |s: f64, v| s.max((f64::from(*v) - behind).abs()));
            assert!(strength <= 24.0);
            let picture = filtered(&[background(1, object)], &pictures, 0);
            let moved = centroid(&picture, 16.0, place, radius + 8.0).distance(place);
            // The worst that any pattern this strong could do to a disc: all of it
            // for one half and against the other. The centre of half a disc is
            // 4 / (3 pi) of the radius from the middle.
            let limit = strength / (contrast - strength) * 4.0 * radius / (3.0 * PI);
            assert!(moved < limit, "{moved} against {limit}");
            worst = worst.max(moved);
        }
    }
    println!("a patterned background moves the centre by up to {worst:.3} px");
    assert!(worst < 1.1, "{worst}");
}

/// A ball falling faster and faster to the right, ten frames of it.
fn throw(object: Object, step: f64) -> (Vec<Point>, Vec<Yuv>) {
    let scene = plain(is_light(object));
    let place = |i: usize| Point::new(20.3 + step * i as f64, 60.6);
    let places: Vec<Point> = (0..5).map(place).collect();
    let pictures = places.iter().map(|p| at(&scene, *p)).collect();
    (places, pictures)
}

#[test]
fn trails_fade_with_age_and_leave_a_clear_object_alone() {
    for object in BOTH {
        let (places, pictures) = throw(object, 28.0);
        let picture = filtered(&[trails(4, object)], &pictures, 4);
        let shade = |p: Point| {
            let grey = f64::from(picture.data[p.y as usize * 160 + p.x as usize]);
            (grey - f64::from(pictures[0].data[0])).abs()
        };
        assert!(shade(places[4]) > shade(places[3]));
        assert!(shade(places[3]) > shade(places[2]));
        // One frame too old.
        assert_eq!(shade(places[0]), 0.0);
        let behind = f64::from(pictures[4].data[0]);
        let centre = |p: &Yuv| centroid(p, behind, places[4], 13.5);
        assert!(centre(&picture).distance(centre(&pictures[4])) < 0.02);
    }
}

#[test]
fn trails_and_strobes_drag_a_slow_object_back() {
    let (places, pictures) = throw(Object::Light, 4.0);
    for filter in [trails(4, Object::Light), strobe(1, 4, Object::Light)] {
        let chain = Chain::new(std::slice::from_ref(&filter), clip_of(&pictures)).unwrap();
        assert_eq!(chain.cautions().len(), 1);
        let picture = filtered(&[filter], &pictures, 4);
        assert!(centroid(&picture, 60.0, places[4], 25.0).x < places[4].x - 1.0);
    }
}

#[test]
fn a_strobe_keeps_full_images_at_even_times() {
    for object in BOTH {
        let (places, pictures) = throw(object, 28.0);
        let picture = filtered(&[strobe(2, 2, object)], &pictures, 3);
        let shown = |i: usize| {
            let k = places[i].y as usize * 160 + places[i].x as usize;
            picture.data[k] == pictures[i].data[k]
        };
        // Frames 0 and 2 are lit, and 3 is now.
        assert_eq!([0, 1, 2, 3].map(shown), [true, false, true, true]);
        let picture = filtered(&[strobe(2, 1, object)], &pictures, 3);
        let k = places[0].y as usize * 160 + places[0].x as usize;
        assert_eq!(picture.data[k], pictures[3].data[0]);
    }
}

#[test]
fn strobe_colour_comes_from_the_image_that_shows() {
    let pictures = flat(&[(150, 90), (60, 200), (100, 128)]);
    let seen = |object| {
        let picture = filtered(&[strobe(1, 5, object)], &pictures, 2);
        (picture.data[0], picture.data[4])
    };
    assert_eq!(seen(Object::Light), (150, 90));
    assert_eq!(seen(Object::Dark), (60, 200));
}

#[test]
fn impossible_settings_are_refused() {
    let clip = clip_of(&flat(&[(0, 0); 4]));
    for (filter, words) in [
        (background(4, Object::Light), "past the end of the video"),
        (average(1, Combine::Mean), "from 2 to 50"),
        (average(51, Combine::Mean), "from 2 to 50"),
        (trails(0, Object::Dark), "from 2 to 50"),
        (strobe(0, 5, Object::Dark), "from 1 to 10000"),
        (strobe(5, 0, Object::Dark), "from 1 to 50"),
    ] {
        let error = Chain::new(std::slice::from_ref(&filter), clip).err();
        let said = error.map(|e| e.to_string()).unwrap_or_default();
        assert!(said.contains(words), "{filter:?} gave {said:?}");
    }
}

#[test]
fn holding_too_many_large_pictures_is_refused() {
    let clip = |width, height, frames| Clip {
        width,
        height,
        frames,
    };
    let chain = [average(50, Combine::Mean)];
    assert!(Chain::new(&chain, clip(1920, 1080, 900)).is_ok());
    // A 4K picture takes 12.4 MB.
    let error = Chain::new(&chain, clip(3840, 2160, 900)).err().unwrap();
    assert!(error.to_string().contains("more than 512 MB"), "{error}");
    // There are only so many to hold.
    assert!(Chain::new(&chain, clip(3840, 2160, 3)).is_ok());
    let many = vec![strobe(9, 50, Object::Dark); 4];
    assert!(Chain::new(&many, clip(1920, 1080, 900)).is_err());
}

/// Everything but these frames can be read.
fn without(pictures: &[Yuv], gone: &[usize], i: usize) -> Result<Option<Made>, FilterError> {
    let picture = || Arc::new(pictures[i].clone()).into();
    Ok((!gone.contains(&i)).then(picture))
}

#[test]
fn frames_that_cannot_be_read_are_left_out_and_that_is_told() {
    let pictures: Vec<Yuv> = (0..12).map(|i| grain(8, 8, i)).collect();
    let mean = average(4, Combine::Mean);
    let made = |filter: &Filter, gone: &[usize], index| {
        let mut player = player(std::slice::from_ref(filter), &pictures);
        let made = player.picture_with_gaps(index, |i| without(&pictures, gone, i));
        made.unwrap()
    };
    let one = made(&mean, &[8], 9).unwrap();
    assert!(one.has_gaps);
    // The mean of the three that are left, as after the beginning of a clip.
    let left = [6, 7, 9].map(|i| pictures[i].clone());
    assert_eq!(
        *one.picture,
        filtered(std::slice::from_ref(&mean), &left, 2)
    );
    assert!(
        !made(&mean, &[5, 10], 9).unwrap().has_gaps,
        "none of its own"
    );

    // The lightest of all needs no place for a missing one: a black picture is as good.
    for filter in [trails(4, Object::Light), strobe(2, 4, Object::Light)] {
        let one = made(&filter, &[8], 9).unwrap();
        assert!(one.has_gaps);
        let mut dark = pictures.clone();
        dark[8] = Yuv::new(8, 8, [[16; 64].as_slice(), &[128; 32]].concat()).unwrap();
        let luma = |yuv: &Yuv| yuv.plane(0).0.to_vec();
        assert_eq!(luma(&one.picture), luma(&filtered(&[filter], &dark, 9)));
    }
    // The frame itself and the background are needed.
    for filter in [mean, trails(4, Object::Light), strobe(2, 4, Object::Dark)] {
        assert!(made(&filter, &[9], 9).is_none(), "{filter:?}");
    }
    assert!(made(&background(3, Object::Light), &[3], 9).is_none());
}

#[test]
fn a_gap_is_told_through_all_filters_and_read_once() {
    let pictures: Vec<Yuv> = (0..12).map(|i| grain(8, 8, i)).collect();
    let chain = [average(3, Combine::Mean), trails(3, Object::Light)];
    let mut player = player(&chain, &pictures);
    let mut reads = Vec::new();
    let mut has_gaps = Vec::new();
    for index in 6..12 {
        let made = player.picture_with_gaps(index, |i| {
            reads.push(i);
            without(&pictures, &[5], i)
        });
        has_gaps.push(made.unwrap().unwrap().has_gaps);
    }
    assert_eq!(reads, (2..12).collect::<Vec<_>>());
    assert_eq!(has_gaps, [true, true, true, true, false, false]);
}
