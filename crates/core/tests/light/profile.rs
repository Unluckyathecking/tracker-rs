use crate::picture::{SD, draw, grey, in_pixels, untouched};
use tracker_core::calibration::{Calibration, Scale};
use tracker_core::geom::Point;
use tracker_core::light::{
    Encoding, Light, Line, LineError, Matrix, Range, profile, profile_in_pixels,
};
use tracker_core::project::{Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

fn line(from: (f64, f64), to: (f64, f64), width: f64) -> Line {
    Line {
        from: Point::new(from.0, from.1),
        to: Point::new(to.0, to.1),
        width,
    }
}

#[test]
fn full_strength_colours_match_the_standards() {
    let encoding = |matrix, range| Encoding { matrix, range };
    let sd = encoding(Matrix::Bt601, Range::Limited);
    let hd = encoding(Matrix::Bt709, Range::Limited);
    let jpeg = encoding(Matrix::Bt601, Range::Full);
    // Colour bars at full strength, worked out by hand from the equations of
    // BT.601-7 section 2.5 and BT.709-6 section 3, rounded to whole numbers.
    let bars = [
        (sd, [16, 128, 128], [0, 0, 0]),
        (sd, [235, 128, 128], [255, 255, 255]),
        (sd, [81, 90, 240], [255, 0, 0]),
        (sd, [145, 54, 34], [0, 255, 0]),
        (sd, [41, 240, 110], [0, 0, 255]),
        (sd, [210, 16, 146], [255, 255, 0]),
        (hd, [235, 128, 128], [255, 255, 255]),
        (hd, [63, 102, 240], [255, 0, 0]),
        (hd, [173, 42, 26], [0, 255, 0]),
        (hd, [32, 240, 118], [0, 0, 255]),
        (hd, [78, 214, 230], [255, 0, 255]),
        (jpeg, [255, 128, 128], [255, 255, 255]),
        (jpeg, [150, 44, 21], [0, 255, 0]),
    ];
    for (encoding, stored, rgb) in bars {
        let light = encoding.light(stored.map(f64::from));
        for (found, truth) in [light.red, light.green, light.blue].iter().zip(rgb) {
            let miss = (found - f64::from(truth)).abs();
            assert!(miss < 2.0, "{light:?} for {rgb:?} in {encoding}");
        }
    }
    // Reading one kind as the other is a large mistake, not a small one.
    assert!(sd.light([173.0, 42.0, 26.0]).green > 290.0);
    assert_eq!(Encoding::usual(1920, 1080), hd);
    assert_eq!(Encoding::usual(640, 480), sd);
    // Wide but low: the window shows this one with the older colours.
    assert_eq!(Encoding::usual(1280, 544), sd);
}

#[test]
fn a_slanted_line_reads_between_pixels() {
    let ramp = |x: f64, y: f64| 20.0 + 0.9 * x + 0.5 * y;
    let image = draw(161, 121, |x, y| grey(ramp(x, y)));
    let mapping = in_pixels(161, 121);
    for (to, width) in [
        ((140.3, 100.9), 1.0),
        ((150.0, 12.0), 7.0),
        ((20.7, 110.2), 4.5),
    ] {
        let found = profile(&image, SD, &line((10.2, 15.6), to, width), &mapping).unwrap();
        let end = found.points.last().unwrap();
        assert!(end.pixel.distance(Point::new(to.0, to.1)) < 1e-9);
        let length = Point::new(10.2, 15.6).distance(end.pixel);
        assert!((end.distance - length).abs() < 1e-9);
        for p in &found.points {
            // Whole stored values are 1.16 apart on this scale.
            let miss = p.light.overall - ramp(p.pixel.x, p.pixel.y);
            assert!(miss.abs() < 0.6, "{miss} at {:?}", p.pixel);
            assert!((p.light.red - p.light.overall).abs() < 1e-9);
            assert_eq!(p.clipped, 0.0);
        }
    }
}

#[test]
fn colour_is_read_where_it_lies() {
    let image = draw(80, 60, |x, y| [100.0, 88.0 + x, 98.0 + y]);
    let mapping = in_pixels(80, 60);
    let found = profile(&image, SD, &line((6.3, 5.1), (70.8, 52.4), 1.0), &mapping).unwrap();
    for p in &found.points {
        let truth = SD.light([100.0, 88.0 + p.pixel.x, 98.0 + p.pixel.y]);
        // Half a stored value of rounding, times 1.772 x 255 / 224.
        assert!((p.light.blue - truth.blue).abs() < 1.1, "{:?} {truth:?}", p);
        assert!((p.light.red - truth.red).abs() < 0.9, "{:?} {truth:?}", p);
    }
}

#[test]
fn distance_follows_a_tilted_camera() {
    let see = |x: f64, y: f64| {
        let depth = 4.0 + 0.5 * x - 0.3 * y;
        Point::new(320.0 + 600.0 * x / depth, 240.0 - 600.0 * y / depth)
    };
    let scale = Scale::Rectangle {
        corners: [see(0.0, 0.0), see(1.0, 0.0), see(1.0, 0.8), see(0.0, 0.8)],
        width: 1.0,
        height: 0.8,
    };
    let mapping = untouched(640, 480, Some(scale)).mapping().unwrap();
    let image = draw(640, 480, |_, _| grey(90.0));
    let mark = Line {
        from: see(-0.5, 0.1),
        to: see(1.5, 0.9),
        width: 3.0,
    };
    let found = profile(&image, SD, &mark, &mapping).unwrap();
    for p in &found.points {
        // Undo the pinhole by hand: the line is y = 0.3 + 0.4 x.
        let u = (p.pixel.x - 320.0) / 600.0;
        let x = u * (4.0 - 0.3 * 0.3) / (1.0 - 0.5 * u + 0.12 * u);
        let truth = (x + 0.5) * 1.0f64.hypot(0.4);
        assert!((p.distance - truth).abs() < 1e-9, "{} {truth}", p.distance);
    }
}

#[test]
fn a_wide_line_averages_noise_away() {
    let mut rng = Noise::new(2);
    let image = draw(400, 40, |_, _| grey(100.0 + 8.0 * rng.gaussian()));
    let mapping = in_pixels(400, 40);
    // Through pixel centres, so each of the 16 rows counts once.
    let found = profile(
        &image,
        SD,
        &line((0.5, 20.0), (399.5, 20.0), 16.0),
        &mapping,
    )
    .unwrap();
    assert_eq!(found.points.len(), 400);
    let mean = found.points.iter().map(|p| p.light.overall).sum::<f64>() / 400.0;
    let square = |p: &tracker_core::light::ProfilePoint| (p.light.overall - mean).powi(2);
    let spread = (found.points.iter().map(square).sum::<f64>() / 400.0).sqrt();
    assert!((mean - 100.0).abs() < 0.4, "{mean}");
    assert!((spread - 2.0).abs() < 0.25, "{spread}");
}

#[test]
fn overexposed_red_is_noticed_though_it_looks_dim_overall() {
    // Pure red at full strength between x = 20 and 40, dark elsewhere.
    let image = draw(60, 20, |x, _| {
        if (20.0..40.0).contains(&x) {
            [81.0, 90.0, 240.0]
        } else {
            [30.0, 128.0, 128.0]
        }
    });
    let mapping = in_pixels(60, 20);
    let found = profile(&image, SD, &line((2.5, 10.0), (57.5, 10.0), 4.0), &mapping).unwrap();
    let at = |x: f64| {
        let near = |p: &&tracker_core::light::ProfilePoint| (p.pixel.x - x).abs() < 0.5;
        *found.points.iter().find(near).unwrap()
    };
    assert_eq!(at(30.5).clipped, 1.0);
    assert!(at(30.5).light.overall < 80.0);
    assert_eq!(at(10.5).clipped, 0.0);
    assert!(found.notes.iter().any(|n| n.contains("overexposed")));
    assert!(found.notes[0].contains("BT.601 colour, limited range"));
}

#[test]
fn black_parts_are_noticed_but_not_a_colour_that_is_missing() {
    let image = draw(60, 20, |x, _| {
        if x < 20.0 {
            grey(0.0)
        } else {
            // Red alone: green and blue are at the bottom of their scales.
            [81.0, 90.0, 240.0]
        }
    });
    let mapping = in_pixels(60, 20);
    let found = profile(&image, SD, &line((2.5, 10.0), (57.5, 10.0), 4.0), &mapping).unwrap();
    let black = |x: f64| {
        let near = |p: &&tracker_core::light::ProfilePoint| (p.pixel.x - x).abs() < 0.5;
        found.points.iter().find(near).unwrap().black
    };
    assert_eq!((black(10.5), black(40.5)), (1.0, 0.0));
    assert!(found.notes.iter().any(|n| n.contains("black pixels")));
}

#[test]
fn unusable_lines_are_refused_and_edges_are_not_invented() {
    let image = draw(50, 40, |_, _| grey(200.0));
    let mapping = in_pixels(50, 40);
    let read = |mark: Line| profile(&image, SD, &mark, &mapping);
    let p = (10.0, 10.0);
    assert_eq!(read(line(p, (11.0, 10.0), 1.0)), Err(LineError::TooShort));
    assert_eq!(read(line(p, (51.0, 10.0), 1.0)), Err(LineError::Outside));
    assert_eq!(read(line(p, (f64::NAN, 1.0), 1.0)), Err(LineError::Outside));
    for width in [0.0, f64::NAN, 1e9] {
        assert_eq!(read(line(p, (20.0, 10.0), width)), Err(LineError::BadWidth));
    }
    // Half the width hangs off the top. The rest still averages to 200.
    let found = read(line((0.0, 0.0), (50.0, 0.0), 10.0)).unwrap();
    assert!(
        found
            .notes
            .iter()
            .any(|n| n.contains("outside the picture"))
    );
    let even = |l: Light| (l.overall - 200.0).abs() < 0.6;
    assert!(found.points.iter().all(|p| even(p.light)));
}

#[test]
fn a_line_over_the_horizon_is_refused() {
    // A camera 1.5 m up, looking along the floor. The horizon is at y = 200.
    let see = |x: f64, away: f64| Point::new(320.0 + 600.0 * x / away, 200.0 + 600.0 * 1.5 / away);
    let scale = Scale::Rectangle {
        corners: [see(-1.0, 4.0), see(1.0, 4.0), see(1.0, 8.0), see(-1.0, 8.0)],
        width: 2.0,
        height: 4.0,
    };
    let mapping = untouched(640, 480, Some(scale)).mapping().unwrap();
    let image = draw(640, 480, |_, _| grey(90.0));
    let read = |from, to| {
        let width = 1.0;
        profile(&image, SD, &Line { from, to, width }, &mapping)
    };
    let sky = Point::new(300.0, 100.0);
    assert_eq!(read(see(0.0, 5.0), sky), Err(LineError::NoScale));
    assert_eq!(read(sky, see(0.0, 5.0)), Err(LineError::NoScale));
    assert_eq!(read(sky, Point::new(400.0, 20.0)), Err(LineError::NoScale));
    // Just short of it is still floor, 90 m away.
    let far = read(see(0.0, 5.0), see(0.0, 90.0)).unwrap();
    assert!((far.points.last().unwrap().distance - 85.0).abs() < 1e-6);
}

#[test]
fn axes_and_marks_change_nothing_and_neither_is_needed() {
    // A wall seen from the side, so steeply that it ends before the left edge of the
    // picture. The bottom left corner, which is zero in an untouched clip, is past it.
    let see = |x: f64, y: f64| {
        let depth = 4.0 - 2.0 * x;
        Point::new(320.0 + 600.0 * x / depth, 240.0 - 600.0 * y / depth)
    };
    let (from, to) = (see(0.1, 0.1), see(0.9, 0.5));
    let line_of = |length: f64| Scale::Line {
        a: from,
        b: to,
        length,
    };
    let wall = Scale::Rectangle {
        corners: [see(0.0, 0.0), see(1.0, 0.0), see(1.0, 0.7), see(0.0, 0.7)],
        width: 1.0,
        height: 0.7,
    };
    let image = draw(640, 480, |x, y| grey(20.0 + 0.2 * x + 0.1 * y));
    let width = 5.0;
    let read = |project: &Project| {
        let mapping = project.mapping().unwrap();
        profile(&image, SD, &Line { from, to, width }, &mapping).unwrap()
    };
    for (scale, length) in [
        (None, from.distance(to)),
        (Some(line_of(0.3)), 0.3),
        (Some(wall), 0.8f64.hypot(0.4)),
    ] {
        let bare = untouched(640, 480, scale);
        let mut marked = bare.clone();
        marked.objects.push(TrackedObject::new("Ball"));
        marked.put(0, 3, Mark::by_hand(0.1, Point::new(500.0, 90.0), 8.0));
        let mut placed = marked.clone();
        placed.calibration = Calibration {
            origin: Some(Point::new(410.0, 333.0)),
            angle: 0.7,
            ..placed.calibration
        };
        let plain = read(&bare);
        let end = plain.points.last().unwrap().distance;
        assert!((end - length).abs() < 1e-9 * length, "{end} {length}");
        for other in [read(&marked), read(&placed)] {
            assert_eq!(plain.notes, other.notes);
            assert_eq!(plain.points.len(), other.points.len());
            for (a, b) in plain.points.iter().zip(&other.points) {
                assert_eq!((a.pixel, a.light, a.clipped), (b.pixel, b.light, b.clipped));
                assert!((a.distance - b.distance).abs() < 1e-9 * length);
            }
        }
    }
}

#[test]
fn a_line_is_drawn_within_the_picture_and_read_between_its_points() {
    let size = (640, 480);
    let (from, to) = (Point::new(-0.4, 12.0), Point::new(640.3, 12.0));
    let line = Line::drawn(from, to, 5.0, size).unwrap();
    assert_eq!((line.from.x, line.to.x), (0.0, 640.0));
    assert!(line.is_on_picture(size) && !line.is_on_picture((600, 480)));
    assert_eq!(Line::drawn(to, to, 5.0, size), None);
    assert_eq!(Line::drawn(from, to, 1e9, size).unwrap().width, 480.0);
    let wide = Line {
        width: 481.0,
        ..line
    };
    assert!(!wide.is_on_picture(size));

    let image = draw(64, 24, |x, _| grey(2.0 * x));
    let (from, to) = (Point::new(2.0, 12.0), Point::new(62.0, 12.0));
    let line = Line::drawn(from, to, 3.0, (64, 24)).unwrap();
    let profile = profile_in_pixels(&image, SD, &line).unwrap();
    let there = profile.pixel_at(20.3).unwrap();
    assert!(there.distance(Point::new(22.3, 12.0)) < 1e-9, "{there:?}");
    let light = profile.light_at(20.3).unwrap();
    assert!((light.overall - 44.6).abs() < 1.0, "{light:?}");
    assert!(profile.light_at(61.0).is_none() && profile.light_at(-1.0).is_none());
}
