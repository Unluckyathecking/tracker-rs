//! With real video and real tracking.

use super::*;
use person::sample::{go_to, open_sample};
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use tracker_app::model::Step;
use tracker_core::demo;
use tracker_core::follow::TAKEN_BACK;
use tracker_core::image::Yuv;
use tracker_core::video::{Codec, encode};

/// From nothing to a graph, as in every other test.
const MOST_ACTIONS: usize = 6;

/// The one exception, for a clip chosen through the file dialog when the first click asks:
/// the dialog takes one action more than dropping the file, and the answer takes another.
/// It has to be gone before a release.
const MOST_ACTIONS_WITH_A_DIALOG_AND_A_QUESTION: usize = 7;

/// The other one, for a clip chosen through the file dialog when the first click finds
/// nothing: again the dialog takes one more, and so does the drag. It has to be gone before
/// a release too.
const MOST_ACTIONS_WITH_A_DIALOG_AND_NOTHING_FOUND: usize = 7;

const FRAMES: usize = 24;
const BALL: f64 = 18.0;
const BOARD: Point = Point { x: 320.0, y: 240.0 };

fn rolled(frame: usize) -> Point {
    Point::new(260.0 + 5.0 * frame as f64, 290.0)
}

/// Middle, radius and brightness. The first is in front.
type Disc = (Point, f64, u8);

fn paint(discs: &[Disc]) -> Yuv {
    picture(|p| {
        let is_here = |(at, radius, _): &&Disc| p.distance(*at) < *radius;
        discs.iter().find(is_here).map_or(100, |(_, _, grey)| *grey)
    })
}

fn picture(grey: impl Fn(Point) -> u8) -> Yuv {
    let (width, height) = (640, 480);
    let place = |k: usize| Point::new((k % width) as f64 + 0.5, (k / width) as f64 + 0.5);
    let mut data: Vec<u8> = (0..width * height).map(|k| grey(place(k))).collect();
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

/// A ball in the light, as in most real clips: darker towards its rim, ever faster, and a
/// little lighter at the top. One picture cannot tell whether that is something blurred in
/// front of it, so the program always asks.
fn lit_ball(folder: &TempDir) -> PathBuf {
    write(folder, |frame| {
        picture(|p| {
            let away = (p - rolled(frame)) * (1.0 / BALL);
            let out = away.length().powi(2);
            let lit = 225.0 - 40.0 * out - 6.0 * away.y;
            if out < 1.0 { lit.round() as u8 } else { 135 }
        })
    })
}

/// Up to where the object is to be shown, with a length set.
fn open<'a>(size: Vec2, clip: PathBuf) -> Person<'a> {
    open_by(size, clip, true)
}

fn open_by<'a>(size: Vec2, clip: PathBuf, is_dropped: bool) -> Person<'a> {
    let mut person = show(size, &clip, is_dropped);
    set_length(&mut person);
    person
}

fn show<'a>(size: Vec2, clip: &Path, is_dropped: bool) -> Person<'a> {
    let mut person = Person::at(size);
    if is_dropped {
        person.drop_file(clip);
    } else {
        person.click("Choose a video");
        let question = person.question();
        person.answer(question, clip);
    }
    person.wait("the clip to open", |p| p.shows_video());
    person
}

fn set_length(person: &mut Person<'_>) {
    person.drag_on_video(Point::new(100.0, 40.0), Point::new(500.0, 40.0));
    person.type_text("1");
    person.press(Key::Enter);
}

fn assert_is_followed(person: &Person<'_>) {
    let marks = &person.session().object().marks;
    assert_eq!(marks.len(), FRAMES);
    for (frame, mark) in marks {
        let off = mark.pixel.distance(rolled(*frame));
        assert!(off < 1.0, "{off} in frame {frame}");
    }
}

#[test]
fn one_more_click_says_that_a_ball_in_the_light_is_meant() {
    for (is_dropped, way, most) in [
        (true, "dropped clip", MOST_ACTIONS),
        (
            false,
            "file dialog",
            MOST_ACTIONS_WITH_A_DIALOG_AND_A_QUESTION,
        ),
    ] {
        for size in [LAPTOP_AT_200, LAPTOP] {
            let folder = TempDir::new().unwrap();
            let mut person = open_by(size, lit_ball(&folder), is_dropped);
            let has_asked = person.click_the_circle_at(rolled(0));
            assert!(has_asked, "or this counts something else, at {size}");
            person.wait("tracking to end", |p| p.is_tracked());
            assert_is_followed(&person);
            person.tell_actions(&format!("{way}, ball in the light, to graph"), has_asked);
            assert_eq!(person.did.len(), most, "{:#?}", person.did);

            person.press_with(Modifiers::COMMAND, Key::Z);
            assert!(person.session().object().marks.is_empty());
            assert_eq!(person.session().step(), Step::Object);

            person.press_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
            person.did.truncate(most);
            person.click("Parabola");
            person.tell_actions(&format!("{way}, ball in the light, to curve"), has_asked);
        }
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
        assert_is_followed(&person);
        assert!(person.did.len() <= 6, "{:#?}", person.did);
    }
}

/// How many actions a slow-motion clip takes, exactly. All but the first are over the limit
/// for other clips. That has to be gone before a release, but for a typed speed.
#[test]
fn a_slow_motion_clip_takes_a_few_actions_more() {
    for (is_asked, is_dropped, is_typed, actions) in [
        (false, true, false, 6),
        (false, false, false, 7),
        (false, true, true, 7),
        (false, false, true, 8),
        (true, true, false, 7),
        (true, false, false, 8),
        (true, true, true, 8),
        (true, false, true, 9),
    ] {
        for size in [LAPTOP_AT_200, LAPTOP] {
            let folder = TempDir::new().unwrap();
            let (clip, ball, frames) = if is_asked {
                (lit_ball(&folder), rolled(0), FRAMES)
            } else {
                let clip = folder.path().join("throw.mp4");
                demo::write(&clip).unwrap();
                (clip, demo::pixel(0.0), demo::FRAMES)
            };
            let mut person = show(size, &clip, is_dropped);
            if is_typed {
                person.click("Other speed, in frames a second");
                person.type_text("300");
            } else {
                person.click("Filmed at 240/s");
            }
            set_length(&mut person);
            let has_asked = person.click_the_circle_at(ball);
            assert_eq!(has_asked, is_asked, "or this counts something else");
            person.wait("tracking to end", |p| p.is_tracked());
            assert_eq!(person.session().object().marks.len(), frames);
            let rate = if is_typed { 300.0 } else { 240.0 };
            assert_eq!(person.session().project().filmed_at, Some(rate));
            let way = if is_dropped {
                "dropped clip"
            } else {
                "file dialog"
            };
            let speed = if is_typed { "typed" } else { "from a button" };
            person.tell_actions(&format!("{way}, speed {speed}, to graph"), has_asked);
            assert_eq!(person.did.len(), actions, "{:#?}", person.did);
        }
    }
}

/// The board holds each click on the ball as well, so the first answer only asks about the
/// ball. This takes one action more than any limit here allows, so it only says how many.
/// That has to be gone before a release.
#[test]
fn clicks_on_a_ball_in_front_of_a_board_follow_the_ball() {
    for (is_dropped, way) in [(true, "dropped clip"), (false, "file dialog")] {
        for size in [LAPTOP_AT_200, LAPTOP] {
            let folder = TempDir::new().unwrap();
            let mut person = open_by(size, board(&folder), is_dropped);
            person.click_on_video(rolled(0));
            person.wait("the question", |p| p.session().is_asking());
            let is_overlap = person.session().has_other_outlines();
            assert!(is_overlap, "or this tests something else, at {size}");
            person.look();
            person.click_on_video(rolled(0));
            assert!(!person.session().is_following(), "at {size}");
            assert!(person.session().object().marks.is_empty(), "at {size}");
            let radius = person.session().offered().unwrap().radius;
            assert!((radius / BALL - 1.0).abs() < 0.2, "{radius} at {size}");
            person.click_on_video(rolled(0));
            person.wait("tracking to end", |p| p.is_tracked());
            assert_is_followed(&person);
            person.tell_actions(&format!("{way}, ball in front of a disc, to graph"), true);
        }
    }
}

/// Half the size of a block that slides.
const HALF: Point = Point { x: 45.0, y: 9.0 };

fn block(folder: &TempDir) -> PathBuf {
    write(folder, |frame| {
        picture(|p| {
            let off = p - rolled(frame);
            let is_here = off.x.abs() < HALF.x && off.y.abs() < HALF.y;
            if is_here { 250 } else { 100 }
        })
    })
}

/// No circle fits a long block, so a click on it finds nothing.
fn graph_the_block(size: Vec2, is_dropped: bool, way: &str, most: usize) {
    let folder = TempDir::new().unwrap();
    let mut person = open_by(size, block(&folder), is_dropped);
    person.click_on_video(rolled(0));
    person.wait("an answer", |p| p.session().is_asking());
    let offered = person.session().offered();
    assert_eq!(offered, None, "or this counts something else");
    assert!(person.sees("No clear edge found here."), "at {size}");
    person.drag_on_video(rolled(0), rolled(0) + Point::new(HALF.x, 0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    assert_is_followed(&person);
    let what = format!("{way}, nothing found, then a drag");
    person.tell_actions(&format!("{what}, to graph"), true);
    assert_eq!(person.did.len(), most, "{:#?}", person.did);
    person.click("Parabola");
    person.tell_actions(&format!("{what}, to curve"), true);
}

#[test]
fn a_click_that_finds_nothing_and_one_drag_lead_to_a_graph() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        graph_the_block(size, true, "dropped clip", MOST_ACTIONS);
    }
}

#[test]
fn so_they_do_with_a_clip_from_the_file_dialog() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let most = MOST_ACTIONS_WITH_A_DIALOG_AND_NOTHING_FOUND;
        graph_the_block(size, false, "file dialog", most);
    }
}

#[test]
fn the_window_comes_to_rest_with_a_graph_on_show() {
    let folder = TempDir::new().unwrap();
    let mut person = open(LAPTOP, board(&folder));
    person.drag_on_video(rolled(0), rolled(0) + Point::new(0.0, BALL));
    person.wait("tracking to end", |p| p.is_tracked());
    assert_is_followed(&person);
    assert!(person.graph_height() > 0.0);
    assert!(!twice::never_rests(&mut person), "a graph");
    person.click("Parabola");
    assert!(!twice::never_rests(&mut person), "a graph with a curve");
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
