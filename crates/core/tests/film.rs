//! Clips with the track drawn on them, read back and compared with what the window shows.

#[allow(dead_code, reason = "only the damaged clips need all of it")]
mod made;

use made::{Clip as File, clip};
use std::num::NonZeroUsize;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};
use tracker_core::demo;
use tracker_core::drawing::{Colour, Drawing, Figure, When};
use tracker_core::film::{Film, FilmError, Shape, Track};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::{Clip, ClipRange, Mark, Project, TrackedObject};
use tracker_core::synth::Scene;
use tracker_core::trail::{Label, Labels, Reach, Trail};
use tracker_core::video::{Codec, Frame, Picture, Stop, Video, VideoError, encode, find_ffmpeg};

const GREEN: [u8; 3] = [0x20, 0xe0, 0x20];
const RED: [u8; 3] = [0xe0, 0x20, 0x20];
const ORANGE: [u8; 3] = [0xf2, 0xa9, 0x3b];

fn range(start: usize, end: usize, step: usize) -> ClipRange {
    ClipRange {
        start,
        end,
        step: NonZeroUsize::new(step).unwrap(),
    }
}

fn sample(name: &str) -> (File, Video) {
    let file = clip(name);
    demo::write(&file.0).unwrap();
    let video = Video::open(&file.0).unwrap();
    (file, video)
}

/// The first objects of the project, green and then red, with nothing else drawn.
fn film(project: Project, range: ClipRange) -> Film {
    let looks = [(GREEN, Shape::Circle), (RED, Shape::Diamond)];
    let objects = project.objects.iter().zip(looks).enumerate();
    let tracks = objects.map(|(object, (named, (colour, shape)))| Track {
        object,
        name: named.name.clone(),
        colour,
        shape,
        trail: None,
    });
    Film {
        tracks: tracks.collect(),
        project,
        range,
        ring: ORANGE,
        axes: false,
        words: false,
        drawings: Vec::new(),
    }
}

/// Write it and read it back, with what was said about it.
fn write(film: &Film, video: &Video, name: &str) -> (Video, Vec<Frame>, Vec<String>) {
    let file = clip(name);
    let notes = film
        .write(video, &file.0, &Stop::default(), |_| {})
        .unwrap();
    let written = Video::open(&file.0).unwrap();
    let frames = every(&written);
    (written, frames, notes)
}

/// The pictures as the window gets them.
fn every(video: &Video) -> Vec<Frame> {
    let full = Picture::Rgba {
        max_width: usize::MAX,
    };
    let frames = video.frames(0, full).unwrap();
    frames.map(Result::unwrap).collect()
}

fn at(frame: &Frame, x: usize, y: usize) -> [u8; 3] {
    let start = 4 * (y * frame.width + x);
    frame.data[start..start + 3].try_into().unwrap()
}

/// The largest difference in red, green or blue.
fn apart(a: [u8; 3], b: [u8; 3]) -> u8 {
    (0..3).map(|n| a[n].abs_diff(b[n])).max().unwrap()
}

/// The pixels that something was drawn on. Compression changes the rest a little.
fn drawn(film: &Frame, plain: &Frame) -> Vec<Point> {
    assert_eq!((film.width, film.height), (plain.width, plain.height));
    let all = (0..film.width * film.height).map(|n| (n % film.width, n / film.width));
    let drawn = all.filter(|&(x, y)| apart(at(film, x, y), at(plain, x, y)) > 60);
    drawn
        .map(|(x, y)| Point::new(x as f64 + 0.5, y as f64 + 0.5))
        .collect()
}

fn is_near(places: &[Point], place: Point, reach: f64) -> bool {
    places.iter().any(|at| at.distance(place) < reach)
}

/// The ball of the sample in every frame, at these places of the picture shown.
fn ball(video: &Video, place: impl Fn(Point) -> Point) -> Project {
    let mut project = Project::new(Clip::of(video));
    project.objects = vec![TrackedObject::new("Ball")];
    for frame in 0..video.frame_count() {
        let at = place(demo::pixel(demo::time(frame)));
        project.put(0, frame, Mark::by_hand(video.time(frame), at, 30.0));
    }
    project
}

#[test]
fn each_frame_keeps_its_own_time() {
    let (_file, video) = sample("film-times.mp4");
    let mut project = ball(&video, |at| at);
    project.range = Some(range(5, 50, 3));
    let film = film(project, range(5, 50, 3));
    assert_eq!(film.frames(), 16);
    let to = clip("film-times-out.mp4");
    let mut told = Vec::new();
    let notes = film.write(&video, &to.0, &Stop::default(), |n| told.push(n));
    assert_eq!(notes.unwrap(), Vec::<String>::new());
    assert_eq!(told, (1..=16).collect::<Vec<_>>());

    let written = Video::open(&to.0).unwrap();
    assert_eq!((written.width, written.height), (640, 480));
    assert_eq!(written.frame_count(), 16);
    let plain = every(&video);
    for (n, frame) in every(&written).iter().enumerate() {
        let source = 5 + 3 * n;
        // They are not even, so a steady rate would be off by milliseconds.
        let time = video.time(source) - video.time(5);
        assert!((written.time(n) - time).abs() < 5e-5, "{n}");
        // It is that frame's own ring, around that frame's own ball.
        let ink = drawn(frame, &plain[source]);
        let ball = demo::pixel(demo::time(source));
        let ring = (0..60).filter(|k| {
            let out = Point::new(30.0, 0.0).rotated(std::f64::consts::TAU * f64::from(*k) / 60.0);
            is_near(&ink, ball + out, 1.5)
        });
        assert!(ring.count() > 50, "{n}");
    }
}

/// A copy of a clip whose pixels are said to have another shape.
fn with_pixels(from: &Path, shape: &str, name: &str) -> File {
    let file = clip(name);
    let made = Command::new(find_ffmpeg().unwrap())
        .args(["-loglevel", "error", "-nostdin", "-y", "-i"])
        .arg(from)
        .args(["-vf", &format!("setsar={shape}"), "-c:v", "mpeg4"])
        .args(["-q:v", "2"])
        .arg(&file.0)
        .status()
        .unwrap();
    assert!(made.success());
    file
}

/// Say in the file that it was filmed with the camera on its side, as phones do.
fn turn(path: &Path) {
    let mut data = std::fs::read(path).unwrap();
    let header = data.windows(4).position(|name| name == b"tkhd").unwrap();
    // The times and other numbers come first.
    let matrix = header + 4 + 40;
    let one = 0x1_0000_i32;
    let turned = [0, one, 0, -one, 0, 0, 0, 0, 0x4000_0000];
    for (n, value) in turned.into_iter().enumerate() {
        data[matrix + 4 * n..][..4].copy_from_slice(&value.to_be_bytes());
    }
    std::fs::write(path, data).unwrap();
}

#[test]
fn the_track_lies_where_the_window_shows_it() {
    let file = clip("film-place.mp4");
    // At a steady rate, or ffmpeg would repeat frames in the copies.
    let pictures = (0..25).map(|n| Scene::default().render(demo::pose(n), n as u64));
    let codec = Codec::Mpeg4 { quality: 2 };
    encode(&file.0, 60.0, codec, None, pictures).unwrap();
    let wide = with_pixels(&file.0, "3/2", "film-wide.mp4");
    let turned = with_pixels(&file.0, "1/1", "film-turned.mp4");
    let both = with_pixels(&file.0, "3/2", "film-both.mp4");
    turn(&turned.0);
    turn(&both.0);
    for (file, is_turned, size) in [
        (&file, false, (640, 480)),
        (&wide, false, (960, 480)),
        (&turned, true, (480, 640)),
        (&both, true, (320, 640)),
    ] {
        let video = Video::open(&file.0).unwrap();
        assert_eq!((video.width, video.height), size, "{}", file.0.display());
        let shown = |at: Point| {
            let (x, y) = (at.x / 640.0, at.y / 480.0);
            let (x, y) = if is_turned { (1.0 - y, x) } else { (x, y) };
            Point::new(x * size.0 as f64, y * size.1 as f64)
        };
        let mut project = ball(&video, shown);
        // Only one place, so that all that is drawn is around it.
        project.objects[0].marks.retain(|frame, _| *frame == 20);
        let (_, frames, _) = write(
            &film(project, range(20, 20, 1)),
            &video,
            "film-place-out.mp4",
        );
        let plain = &every(&video)[20];
        let place = shown(demo::pixel(demo::time(20)));
        // The ball is there, which is far brighter than what is behind it.
        let middle = at(plain, place.x as usize + 5, place.y as usize + 5);
        assert!(middle[0] > 150, "{size:?}: {middle:?}");
        let ink = drawn(&frames[0], plain);
        let sum = ink.iter().fold(Point::new(0.0, 0.0), |sum, at| sum + *at);
        let centre = sum * (1.0 / ink.len() as f64);
        assert!(
            centre.distance(place) < 0.7,
            "{size:?}: {centre:?} {place:?}"
        );
        let far = ink.iter().map(|at| at.distance(place)).fold(0.0, f64::max);
        assert!((29.0..34.0).contains(&far), "{size:?}: {far}");
    }
}

/// Two objects in the first frames, each 40 pixels further along in each. The first was
/// not found in frame 3, and its place in frame 1 is far off and left out.
fn marked(video: &Video) -> Project {
    let mut project = Project::new(Clip::of(video));
    project.objects = vec![TrackedObject::new("Ball"), TrackedObject::new("Cart")];
    for (object, y) in [(0, 200.5), (1, 350.5)] {
        for frame in 0..6 {
            let pixel = Point::new(150.5 + 40.0 * frame as f64, y);
            project.put(object, frame, Mark::by_hand(video.time(frame), pixel, 5.0));
        }
    }
    let ball = &mut project.objects[0];
    ball.marks.remove(&3);
    ball.missed.insert(3);
    ball.marks.get_mut(&1).unwrap().pixel.y = 100.5;
    ball.left_out.insert(1);
    project.calibration.origin = Some(Point::new(480.5, 300.5));
    project
}

#[test]
fn paths_grow_and_are_broken_where_nothing_was_found() {
    let (_file, video) = sample("film-paths.mp4");
    let plain = every(&video);
    let film = film(marked(&video), range(0, 5, 1));
    let (_, frames, _) = write(&film, &video, "film-paths-out.mp4");
    let ink: Vec<_> = frames
        .iter()
        .zip(&plain)
        .map(|(f, p)| drawn(f, p))
        .collect();
    let has = |n: usize, x: f64, y: f64| is_near(&ink[n], Point::new(x, y), 2.0);
    for n in 0..6 {
        let x = 150.5 + 40.0 * n as f64;
        // Back to the first place, and no further on than this frame.
        for before in 0..n {
            assert!(has(n, 170.5 + 40.0 * before as f64, 350.5), "{n}");
        }
        assert!(!has(n, x + 20.0, 350.5), "{n}");
        // A ring six pixels out, the least there is.
        assert!(has(n, x, 356.5) && !has(n, x, 366.5), "{n}");
    }
    // The place that is left out is drawn, but no line goes there.
    assert!(has(5, 190.5, 100.5) && !has(5, 170.5, 150.5));
    assert!(has(5, 190.5, 200.5));
    // Nobody knows the way from frame 2 to frame 4.
    assert!(!has(5, 270.5, 200.5) && has(5, 330.5, 200.5));
}

/// The same two objects, with this much of their tracks.
#[test]
fn a_track_is_drawn_as_far_as_was_chosen() {
    let (_file, video) = sample("film-trails.mp4");
    let plain = every(&video);
    let mut project = marked(&video);
    // The cart was followed, and its place in frame 4 is to check.
    let cart = &mut project.objects[1];
    for (frame, mark) in &mut cart.marks {
        mark.run = Some(1);
        mark.cov = tracker_core::geom::Cov2::round(if *frame == 0 { 0.0 } else { 0.1 });
    }
    cart.to_check.insert(4);
    let ink = |reach: Reach, is_joined: bool| -> Vec<Vec<Point>> {
        let mut film = film(project.clone(), range(0, 5, 1));
        for track in &mut film.tracks {
            track.trail = Some(Trail {
                reach,
                is_joined,
                labels: None,
            });
        }
        let (_, frames, _) = write(&film, &video, "film-trails-out.mp4");
        let pairs = frames.iter().zip(&plain);
        pairs.map(|(film, plain)| drawn(film, plain)).collect()
    };
    let x = |frame: usize| 150.5 + 40.0 * frame as f64;
    // For each reach, the places of the cart to be seen in frame 3 and in frame 4.
    for (reach, places) in [
        // The place to check is there in its own frame.
        (Reach::Nothing, [vec![], vec![4]]),
        (Reach::Now, [vec![3], vec![4]]),
        (Reach::Last(2), [vec![2, 3], vec![3, 4]]),
        (Reach::UpToNow, [vec![0, 1, 2, 3], vec![0, 1, 2, 3, 4]]),
        (
            Reach::Whole,
            [vec![0, 1, 2, 3, 4, 5], vec![0, 1, 2, 3, 4, 5]],
        ),
    ] {
        for is_joined in [false, true] {
            let ink = ink(reach, is_joined);
            for (now, places) in [3, 4].into_iter().zip(&places) {
                let has = |x: f64, y: f64| is_near(&ink[now], Point::new(x, y), 2.0);
                let told = format!("{reach:?} {is_joined} {now}");
                for frame in 0..6 {
                    // The outside of a point, and that of the triangle.
                    let is_there = places.contains(&frame);
                    let y = if frame == 4 { 344.5 } else { 350.5 };
                    assert_eq!(has(x(frame), y), is_there, "{told} {frame}");
                    if frame == 5 {
                        continue;
                    }
                    let both = [frame, frame + 1].map(|n| places.contains(&n));
                    let is_line = is_joined && both == [true; 2];
                    assert_eq!(has(x(frame) + 20.0, 350.5), is_line, "{told} {frame}");
                }
                // The ball was not found in frame 3.
                assert!(!has(x(3) - 10.0, 200.5), "{told}");
            }
            // The ring of the ball is there with its point only.
            let ring = is_near(&ink[4], Point::new(x(4), 206.5), 1.0);
            assert_eq!(ring, reach != Reach::Nothing, "{reach:?}");
        }
    }
}

#[test]
fn labels_stand_beside_the_points_that_are_there() {
    let (_file, video) = sample("film-labels.mp4");
    let plain = every(&video);
    let mut project = marked(&video);
    project.objects.remove(0);
    let ink = |reach: Reach, words: bool| -> Vec<Vec<Point>> {
        let mut film = film(project.clone(), range(0, 5, 1));
        film.words = words;
        film.tracks[0].trail = Some(Trail {
            reach,
            is_joined: false,
            labels: Some(Labels {
                what: Label::Frame,
                every: 2,
            }),
        });
        let (_, frames, _) = write(&film, &video, "film-labels-out.mp4");
        let pairs = frames.iter().zip(&plain);
        pairs.map(|(film, plain)| drawn(film, plain)).collect()
    };
    // Above the point of a frame, and clear of its ring.
    let labels = |ink: &[Point]| -> Vec<usize> {
        let has = |frame: &usize| {
            let x = 150.5 + 40.0 * *frame as f64;
            let above = |at: &&Point| (at.x - x).abs() < 8.0 && (328.0..342.0).contains(&at.y);
            ink.iter().filter(above).count() > 15
        };
        (0..6).filter(has).collect()
    };
    let shown = |reach, now: usize| labels(&ink(reach, true)[now]);
    assert_eq!(shown(Reach::Whole, 1), [0, 2, 4]);
    assert_eq!(shown(Reach::UpToNow, 3), [0, 2]);
    assert_eq!(shown(Reach::Last(2), 3), [2]);
    // The only point has one, whichever it is.
    assert_eq!(shown(Reach::Now, 3), [3]);
    assert!(shown(Reach::Nothing, 3).is_empty());
    assert!(labels(&ink(Reach::Whole, false)[1]).is_empty());
}

#[test]
fn unused_and_uncertain_places_look_as_they_do_in_the_window() {
    let (_file, video) = sample("film-signs.mp4");
    let mut project = marked(&video);
    project.range = Some(range(2, 59, 1));
    let cart = &mut project.objects[1];
    // Only a place that was followed can be uncertain.
    for (frame, mark) in &mut cart.marks {
        mark.run = Some(1);
        mark.cov = tracker_core::geom::Cov2::round(if *frame == 0 { 0.0 } else { 0.1 });
    }
    cart.to_check.insert(4);
    assert_eq!(project.to_check(1), [4]);
    let film = film(project, range(0, 10, 1));
    let (_, frames, _) = write(&film, &video, "film-signs-out.mp4");
    let last = frames.last().unwrap();
    let colour = |x: usize| at(last, x, 350);
    // White inside, and no line, before the part that is used.
    assert!(apart(colour(150), [255; 3]) < 60, "{:?}", colour(150));
    let between = [colour(170), at(&every(&video)[10], 170, 350)];
    assert!(apart(between[0], between[1]) < 40, "{between:?}");
    // Red inside after it, but for the hollow triangle.
    assert!(apart(colour(270), RED) < 60, "{:?}", colour(270));
    let ink = drawn(last, &every(&video)[10]);
    let sign = |turn: f64| {
        let corner = Point::new(6.0, 0.0).rotated(turn.to_radians());
        is_near(&ink, Point::new(310.5, 350.5) + corner, 1.5)
    };
    assert!(sign(-90.0) && sign(30.0) && sign(150.0));
}

#[test]
fn axes_and_words_are_drawn_when_asked_for() {
    let (_file, video) = sample("film-axes.mp4");
    let plain = every(&video);
    let mut project = marked(&video);
    project.calibration.angle = 30_f64.to_radians();
    let zero = Point::new(480.5, 300.5);
    let ink = |axes: bool, words: bool| {
        let film = Film {
            axes,
            words,
            ..film(project.clone(), range(2, 2, 1))
        };
        let (_, frames, notes) = write(&film, &video, "film-axes-out.mp4");
        assert_eq!(notes, Vec::<String>::new());
        drawn(&frames[0], &plain[2])
    };
    let along = |ink: &[Point], turn: f64| {
        // Up in the picture is towards smaller numbers.
        let way = Point::new(1.0, 0.0).rotated(-turn.to_radians());
        [15.0, 30.0, 45.0].map(|far| is_near(ink, zero + way * far, 1.5)) == [true; 3]
    };
    let corner = |ink: &[Point]| ink.iter().filter(|at| at.x < 110.0 && at.y < 32.0).count();
    let beside = |ink: &[Point]| {
        let name = |at: &&Point| (240.0..275.0).contains(&at.x) && (325.0..342.0).contains(&at.y);
        ink.iter().filter(name).count()
    };
    let with = ink(true, true);
    assert!(along(&with, 30.0) && along(&with, 120.0));
    assert!(!along(&with, 210.0) && !along(&with, 300.0));
    assert!(corner(&with) > 200 && beside(&with) > 80);
    let without = ink(false, false);
    assert!(!along(&without, 30.0) && !along(&without, 120.0));
    assert_eq!((corner(&without), beside(&without)), (0, 0));
}

/// The window reads the colours of a file by the size of its pictures, so they have to be
/// stored as they were.
#[test]
fn colours_stay_as_they_were() {
    let colours = [[84, 128, 128], [100, 90, 180], [140, 170, 100]];
    // Small, small but tall, and HD.
    for (width, height) in [(320, 240), (480, 854), (1280, 720)] {
        for [y, u, v] in colours {
            let mut data = vec![y; width * height];
            data.resize(data.len() + width * height / 4, u);
            data.resize(data.len() + width * height / 4, v);
            let picture = Yuv::new(width, height, data).unwrap();
            let from = clip("film-colour.mp4");
            let codec = Codec::Mpeg4 { quality: 2 };
            encode(&from.0, 30.0, codec, None, vec![picture; 2]).unwrap();
            let video = Video::open(&from.0).unwrap();
            let film = film(Project::new(Clip::of(&video)), range(0, 1, 1));
            let to = clip("film-coloured.mp4");
            film.write(&video, &to.0, &Stop::default(), |_| {}).unwrap();
            let written = Video::open(&to.0).unwrap();
            let frame = written.frames(1, Picture::Yuv).unwrap().next();
            let data = frame.unwrap().unwrap().data;
            let whole = width * height;
            let middle = [whole / 2, whole * 9 / 8, whole * 11 / 8].map(|n| data[n]);
            assert!(apart(middle, [y, u, v]) <= 1, "{middle:?} {y} {u} {v}");
        }
    }
}

#[test]
fn what_cannot_be_shown_is_told() {
    let (_file, video) = sample("film-notes.mp4");
    let mut project = marked(&video);
    project.objects[0].name = "球".into();
    project.calibration.origin = Some(Point::new(-50.0, 300.0));
    let mut film = film(project, range(0, 1, 1));
    (film.axes, film.words) = (true, true);
    let (_, _, notes) = write(&film, &video, "film-notes-out.mp4");
    let notes = notes.join(" ");
    assert!(notes.contains("zero point is outside"), "{notes}");
    assert!(notes.contains("not in the font"), "{notes}");
}

#[test]
fn it_can_be_stopped_at_any_moment() {
    let (_file, video) = sample("film-stop.mp4");
    let film = film(marked(&video), range(0, 59, 1));
    let to = clip("film-stop-out.mp4");
    for when in [0, 1, 20, demo::FRAMES] {
        let stop = Stop::default();
        if when == 0 {
            stop.stop();
        }
        let mut since = Instant::now();
        let stopped = film.write(&video, &to.0, &stop, |n| {
            assert!(n <= when, "it went on after {when}");
            if n == when {
                stop.stop();
                since = Instant::now();
            }
        });
        let took = since.elapsed();
        assert!(
            matches!(stopped, Err(FilmError::Video(VideoError::Cancelled))),
            "{when}: {stopped:?}"
        );
        assert!(took < Duration::from_secs(5), "{when}: {took:?}");
    }
}

#[test]
fn what_does_not_fit_the_video_is_refused() {
    let (_file, video) = sample("film-refused.mp4");
    let to = clip("film-refused-out.mp4");
    let refused = |film: &Film, words: &str| {
        let why = film
            .write(&video, &to.0, &Stop::default(), |_| {})
            .unwrap_err();
        assert!(why.to_string().contains(words), "{why}");
        assert!(!to.0.exists());
    };
    refused(&film(marked(&video), range(3, 60, 1)), "0 to 59");
    refused(&film(marked(&video), range(3, 2, 1)), "0 to 59");
    let mut other = marked(&video);
    other.clip.frames = 61;
    refused(&film(other, range(0, 2, 1)), "not the video");
    let nowhere = clip("no such folder").0.join("film.mp4");
    let film = film(marked(&video), range(0, 2, 1));
    let why = film
        .write(&video, &nowhere, &Stop::default(), |_| {})
        .unwrap_err();
    assert!(why.to_string().starts_with("Could not write"), "{why}");
}

fn drawing(number: u32, figure: Figure, colour: Colour, when: When) -> Drawing {
    Drawing {
        number,
        figure,
        colour,
        when,
    }
}

/// Nothing is tracked, as a teacher may only want to explain the clip.
#[test]
fn drawings_are_only_in_their_own_frames() {
    let (_file, video) = sample("film-drawings.mp4");
    let (a, b) = (Point::new(60.0, 60.0), Point::new(260.0, 160.0));
    let when = When::Frames {
        first: 11,
        last: 14,
    };
    let mut film = film(Project::new(Clip::of(&video)), range(8, 20, 3));
    let ends = [a, b];
    let corners = [Point::new(400.0, 60.0), Point::new(560.0, 180.0)];
    let words = "ramp, 20°".to_owned();
    film.drawings = vec![
        drawing(1, Figure::Line { ends }, Colour::Pink, When::WholeClip),
        drawing(2, Figure::Ellipse { corners }, Colour::Blue, when),
        drawing(
            4,
            Figure::Text {
                at: Point::new(60.0, 300.0),
                words,
            },
            Colour::Yellow,
            when,
        ),
    ];
    let (_, frames, notes) = write(&film, &video, "film-drawings-out.mp4");
    assert_eq!((frames.len(), notes), (5, Vec::<String>::new()));
    let plain = every(&video);
    for (n, frame) in frames.iter().enumerate() {
        let source = 8 + 3 * n;
        let ink = drawn(frame, &plain[source]);
        let is_shown = (11..=14).contains(&source);
        let middle = (a + b) * 0.5;
        assert!(is_near(&ink, a, 3.0) && is_near(&ink, b, 3.0), "{source}");
        assert!(
            apart(
                at(frame, middle.x as usize, middle.y as usize),
                Colour::Pink.rgb()
            ) < 60
        );
        // The ring touches all four sides of its box, and has nothing in the middle.
        for side in [
            (400.0, 120.0),
            (560.0, 120.0),
            (480.0, 60.0),
            (480.0, 180.0),
        ] {
            let side = Point::new(side.0, side.1);
            assert_eq!(is_near(&ink, side, 3.0), is_shown, "{source}: {side:?}");
        }
        assert!(!is_near(&ink, Point::new(480.0, 120.0), 20.0));
        // Yellow letters, on both sides of the place where they begin.
        let is_letter = |p: &&Point| {
            let [r, g, b] = at(frame, p.x as usize, p.y as usize);
            r > 150 && g > 130 && b < 130 && p.y > 250.0
        };
        let letters: Vec<_> = ink.iter().filter(is_letter).collect();
        assert_eq!(letters.is_empty(), !is_shown, "{source}");
        if is_shown {
            let (low, high) = letters
                .iter()
                .fold((a, Point::default()), |(low, high), p| {
                    let low = Point::new(
                        low.x.min(p.x),
                        if low.y == a.y { p.y } else { low.y.min(p.y) },
                    );
                    (low, Point::new(high.x.max(p.x), high.y.max(p.y)))
                });
            assert!((290.0..300.0).contains(&low.y), "{low:?}");
            assert!((300.0..312.0).contains(&high.y), "{high:?}");
            assert!((110.0..170.0).contains(&high.x), "{high:?}");
        }
    }
}

/// Also where the pixels of the file are not square, and where it was turned.
#[test]
fn drawings_lie_where_the_window_shows_them() {
    let file = clip("film-drawn.mp4");
    let pictures = (0..3).map(|n| Scene::default().render(demo::pose(n), n as u64));
    let codec = Codec::Mpeg4 { quality: 2 };
    encode(&file.0, 60.0, codec, None, pictures).unwrap();
    let both = with_pixels(&file.0, "3/2", "film-drawn-both.mp4");
    turn(&both.0);
    for file in [&file, &both] {
        let video = Video::open(&file.0).unwrap();
        let (width, height) = (video.width as f64, video.height as f64);
        let place = |x: f64, y: f64| Point::new(x * width, y * height);
        let corners = [place(0.2, 0.3), place(0.7, 0.8)];
        let mut film = film(Project::new(Clip::of(&video)), range(1, 1, 1));
        let figure = Figure::Rectangle { corners };
        film.drawings = vec![drawing(1, figure, Colour::White, When::WholeClip)];
        let (_, frames, _) = write(&film, &video, "film-drawn-out.mp4");
        let ink = drawn(&frames[0], &every(&video)[1]);
        let [a, b] = corners;
        for corner in [a, b, Point::new(a.x, b.y), Point::new(b.x, a.y)] {
            assert!(
                is_near(&ink, corner, 2.5),
                "{width} by {height}: {corner:?}"
            );
        }
        let is_on_edge = |p: &Point| {
            let from = |at: f64, sides: [f64; 2]| {
                sides
                    .iter()
                    .map(|side| (at - side).abs())
                    .fold(f64::MAX, f64::min)
            };
            from(p.x, [a.x, b.x]).min(from(p.y, [a.y, b.y])) < 5.0
        };
        assert!(ink.iter().all(is_on_edge), "{width} by {height}");
    }
}

#[test]
fn letters_that_the_font_has_not_are_told() {
    let (_file, video) = sample("film-letters.mp4");
    let mut film = film(Project::new(Clip::of(&video)), range(0, 0, 1));
    let at = Point::new(100.0, 100.0);
    for (words, is_told) in [("Kugel fällt", false), ("球", true)] {
        let words = words.to_owned();
        let figure = Figure::Text { at, words };
        film.drawings = vec![drawing(1, figure, Colour::White, When::WholeClip)];
        let (_, _, notes) = write(&film, &video, "film-letters-out.mp4");
        assert_eq!(!notes.is_empty(), is_told, "{notes:?}");
    }
}

/// It would make both hard to read. The time stays where it is for the whole film.
#[test]
fn the_time_is_in_a_corner_without_words() {
    let (_file, video) = sample("film-time.mp4");
    let mut film = film(Project::new(Clip::of(&video)), range(0, 20, 10));
    let (width, height) = (video.width as f64, video.height as f64);
    let corners = [
        Point::new(3.0, 15.0),
        Point::new(width - 3.0, 15.0),
        Point::new(3.0, height - 15.0),
    ];
    // Only in the last frame, but the time has made room from the start.
    let when = When::Frames {
        first: 20,
        last: 20,
    };
    for taken in 0..=3 {
        film.drawings = (corners[..taken].iter().enumerate())
            .map(|(n, at)| {
                let words = "ramp, 20°".to_owned();
                let figure = Figure::Text { at: *at, words };
                drawing(n as u32 + 1, figure, Colour::White, when)
            })
            .collect();
        film.words = false;
        let (_, without, _) = write(&film, &video, "film-time-without.mp4");
        film.words = true;
        let (_, with, _) = write(&film, &video, "film-time-with.mp4");
        for (with, without) in with.iter().zip(&without) {
            let time = drawn(with, without);
            assert!(time.len() > 50, "{taken}: no time");
            let is_there = |p: &Point| {
                (p.x > width / 2.0) == (taken % 2 == 1) && (p.y > height / 2.0) == (taken > 1)
            };
            assert!(time.iter().all(is_there), "{taken}");
        }
    }
}

/// A small one would else have letters that hide it, which the window does not show.
#[test]
fn drawings_are_small_on_a_small_picture() {
    let file = clip("film-small.mp4");
    let scene = Scene {
        width: 160,
        height: 120,
        background: [220.0, 128.0, 128.0],
        texture: 0.0,
        ..Scene::default()
    };
    let pictures = (0..3).map(|n| scene.render(demo::pose(0), n));
    encode(&file.0, 60.0, Codec::Mpeg4 { quality: 2 }, None, pictures).unwrap();
    let video = Video::open(&file.0).unwrap();
    let mut film = film(Project::new(Clip::of(&video)), range(1, 1, 1));
    let figure = Figure::Text {
        at: Point::new(20.0, 30.0),
        words: "ramp".into(),
    };
    film.drawings = vec![drawing(1, figure, Colour::White, When::WholeClip)];
    let (_, frames, _) = write(&film, &video, "film-small-out.mp4");
    let ink = drawn(&frames[0], &every(&video)[1]);
    let low = ink.iter().map(|p| p.y).fold(f64::MAX, f64::min);
    let high = ink.iter().map(|p| p.y).fold(0.0, f64::max);
    assert!((4.0..=8.0).contains(&(high - low + 1.0)), "{low} to {high}");
}
