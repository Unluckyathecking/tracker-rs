//! With real video and real tracking.

use super::*;
use person::sample::{go_to, open_sample};
use std::path::PathBuf;
use tempfile::TempDir;
use tracker_app::model::Step;
use tracker_core::demo;
use tracker_core::follow::TAKEN_BACK;
use tracker_core::image::Yuv;
use tracker_core::video::{Codec, encode};

const FRAMES: usize = 24;
const BALL: f64 = 18.0;
const BOARD: Point = Point { x: 320.0, y: 240.0 };

fn rolled(frame: usize) -> Point {
    Point::new(260.0 + 5.0 * frame as f64, 290.0)
}

/// Middle, radius and brightness. The first is in front.
type Disc = (Point, f64, u8);

fn paint(discs: &[Disc]) -> Yuv {
    let (width, height) = (640, 480);
    let place = |k: usize| Point::new((k % width) as f64 + 0.5, (k / width) as f64 + 0.5);
    let grey = |p: Point| {
        discs
            .iter()
            .find(|(at, radius, _)| p.distance(*at) < *radius)
    };
    let mut data: Vec<u8> = (0..width * height)
        .map(|k| grey(place(k)).map_or(100, |(_, _, grey)| *grey))
        .collect();
    data.resize(Yuv::byte_len(width, height), 128);
    Yuv::new(width, height, data).unwrap()
}

fn write(folder: &TempDir, picture: impl Fn(usize) -> Yuv) -> PathBuf {
    let path = folder.path().join("clip.mkv");
    encode(&path, 30.0, Codec::Lossless, None, (0..FRAMES).map(picture)).unwrap();
    path
}

/// A ball rolling in front of a board that stands out as much as it does.
fn board(folder: &TempDir) -> PathBuf {
    write(folder, |frame| {
        paint(&[(rolled(frame), BALL, 250), (BOARD, 110.0, 170)])
    })
}

/// Up to where the object is to be shown, with a length set.
fn open<'a>(size: Vec2, clip: PathBuf) -> Person<'a> {
    let mut person = Person::at(size);
    person.drop_file(&clip);
    person.wait("the clip to open", |p| p.shows_video());
    person.drag_on_video(Point::new(100.0, 40.0), Point::new(500.0, 40.0));
    person.type_text("1");
    person.press(Key::Enter);
    person
}

fn assert_ball_is_followed(person: &Person<'_>) {
    let marks = &person.session().object().marks;
    assert_eq!(marks.len(), FRAMES);
    for (frame, mark) in marks {
        let off = mark.pixel.distance(rolled(*frame));
        assert!(off < 1.0, "{off} in frame {frame}");
    }
}

#[test]
fn one_more_click_says_which_object_was_meant() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let folder = TempDir::new().unwrap();
        let mut person = open(size, board(&folder));
        person.click_on_video(rolled(0));
        person.wait("the outlines", |p| p.session().is_asking());
        assert_eq!(aim(&person), Aim::Outline, "at {size}");
        assert!(person.session().object().marks.is_empty());
        // The board stands out as well, but less.
        let shown = person.session().offered().unwrap();
        assert!(shown.centre.distance(rolled(0)) < 3.0, "{shown:?}");
        person.click_on_video(rolled(0));
        person.wait("tracking to end", |p| p.is_tracked());
        assert_ball_is_followed(&person);
        person.tell_actions("ball before a board to graph", true);
        // One more than when the program is sure.
        assert_eq!(person.did.len(), 6, "{:#?}", person.did);

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.session().object().marks.is_empty());
        assert_eq!(person.session().step(), Step::Object);
    }
}

#[test]
fn one_drag_is_enough_when_the_program_is_not_sure() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let folder = TempDir::new().unwrap();
        let mut person = open(size, board(&folder));
        person.click_on_video(rolled(0));
        person.wait("the question", |p| p.session().is_asking());
        person.drag_on_video(rolled(0), rolled(0) + Point::new(0.0, BALL));
        person.wait("tracking to end", |p| p.is_tracked());
        assert_ball_is_followed(&person);
        assert!(person.did.len() <= 6, "{:#?}", person.did);
    }
}

/// The ball of this clip has a marking, and a click there can mean either.
#[test]
fn a_click_on_the_marking_of_a_ball_leads_to_a_graph() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let folder = TempDir::new().unwrap();
        let clip = folder.path().join("throw.mp4");
        demo::write(&clip).unwrap();
        let mut person = open(size, clip);
        let pose = demo::pose(0);
        let scene = tracker_core::synth::Scene::default();
        let along = Point::new(pose.angle.cos(), pose.angle.sin());
        let marking = pose.centre + along * (0.45 * scene.radius);
        person.click_on_video(marking);
        person.wait("the question", |p| p.session().is_asking());
        println!("{:?} at {size}", person.session().offered());
        assert!(person.session().object().marks.is_empty());
        person.drag_on_video(pose.centre, pose.centre + Point::new(0.0, scene.radius));
        person.wait("tracking to end", |p| p.is_tracked());
        assert_eq!(person.session().trouble(), None);
        assert_eq!(person.session().object().marks.len(), demo::FRAMES);
    }
}

/// The ball is there in one frame only.
#[test]
fn a_run_that_stops_at_once_says_so_and_leaves_no_point() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let folder = TempDir::new().unwrap();
        let clip = write(&folder, |frame| match frame {
            0 => paint(&[(rolled(0), BALL, 250)]),
            _ => paint(&[]),
        });
        let mut person = open(size, clip);
        person.click_the_circle_at(rolled(0));
        person.wait("tracking to stop", |p| p.session().is_asking());
        assert!(person.session().object().marks.is_empty(), "at {size}");
        assert_eq!((person.session().frame(), aim(&person)), (0, Aim::Circle));
        assert!(person.sees(TAKEN_BACK), "at {size}");
        person.find("Mark by hand");
        let (middle, _) = person.session().circle().unwrap();
        assert!(middle.distance(rolled(0)) < 1.0);
        // And none comes by itself.
        pass(&mut person, 5.0);
        assert!(person.session().object().marks.is_empty());
        person.click("Undo");
        assert_eq!(person.session().object().marks.len(), 1);
    }
}

/// From the open clip to the end of tracking.
#[test]
fn the_keyboard_alone_is_enough() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.tab_to("Skip");
    person.press(Key::Enter);
    person.tab_to("Video. ");
    let middle = Point::new(320.0, 240.0);
    go_to(&mut person, middle, demo::pixel(0.0));
    person.press(Key::Enter);
    person.wait("the circle", |p| p.session().is_asking());
    assert!(person.session().is_settled());
    assert!(person.session().object().marks.is_empty());
    let shown = person.session().offered().unwrap();
    person.press(Key::Enter);
    person.wait("tracking to end", |p| p.is_tracked());
    let marks = &person.session().object().marks;
    assert_eq!((marks.len(), marks[&0].pixel), (demo::FRAMES, shown.centre));
}
