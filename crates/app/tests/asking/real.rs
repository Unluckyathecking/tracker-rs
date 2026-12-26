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
    let mut person = show(size, &clip, true);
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

fn type_length(person: &mut Person<'_>) {
    person.drag_on_video(Point::new(100.0, 40.0), Point::new(500.0, 40.0));
    person.type_text("1");
}

fn set_length(person: &mut Person<'_>) {
    type_length(person);
    person.press(Key::Enter);
}

/// The ways to open a clip, and to go on from the typed length: with Enter, or straight to
/// the click on the object. Each longer way is one action more.
const WAYS: [(bool, bool); 4] = [(true, false), (true, true), (false, false), (false, true)];

fn name_of(is_dropped: bool, enters: bool) -> String {
    let opened = if is_dropped {
        "dropped clip"
    } else {
        "file dialog"
    };
    let next = if enters { "Enter" } else { "no Enter" };
    format!("{opened}, {next}")
}

/// How many actions these ways take, if the shortest takes `least`.
fn actions(least: usize, is_dropped: bool, enters: bool) -> usize {
    least + usize::from(!is_dropped) + usize::from(enters)
}

/// Up to where the object is clicked.
fn open_to_click<'a>(size: Vec2, clip: &Path, is_dropped: bool, enters: bool) -> Person<'a> {
    let mut person = show(size, clip, is_dropped);
    type_length(&mut person);
    if enters {
        person.press(Key::Enter);
    }
    person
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
    for (is_dropped, enters) in WAYS {
        let (way, most) = (name_of(is_dropped, enters), actions(5, is_dropped, enters));
        assert!(enters || most <= MOST_ACTIONS);
        for size in [LAPTOP_AT_200, LAPTOP] {
            let folder = TempDir::new().unwrap();
            let mut person = open_to_click(size, &lit_ball(&folder), is_dropped, enters);
            if enters {
                let has_asked = person.click_the_circle_at(rolled(0));
                assert!(has_asked, "or this counts something else, at {size}");
            } else {
                person.click_twice_after_the_length(rolled(0));
            }
            person.wait("tracking to end", |p| p.is_tracked());
            assert_is_followed(&person);
            person.tell_actions(&format!("{way}, ball in the light, to graph"), true);
            assert_eq!(person.did.len(), most, "{:#?}", person.did);

            person.press_with(Modifiers::COMMAND, Key::Z);
            assert!(person.session().object().marks.is_empty());
            assert_eq!(person.session().step(), Step::Object);

            person.press_with(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
            person.did.truncate(most);
            person.click("Parabola");
            person.tell_actions(&format!("{way}, ball in the light, to curve"), true);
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

/// Where the speed is chosen.
#[derive(Clone, Copy, Debug)]
enum Speed {
    Button,
    Typed,
    /// A narrow window has a list instead of the buttons.
    List,
    TypedInList,
}

impl Speed {
    fn choose(self, person: &mut Person<'_>) {
        match self {
            Self::Button => person.click("Filmed at 240/s"),
            Self::Typed => {
                person.click("Other speed, in frames a second");
                person.type_text("300");
            }
            Self::List => {
                person.click("Slow motion?");
                person.click("240");
            }
            Self::TypedInList => {
                person.click("Slow motion?");
                let is_box = |node: &AccessKitNode<'_>| {
                    node.role() == Role::TextInput && node.label().is_some_and(|l| l == "Other")
                };
                let at = person.window.get_by(is_box).rect().center();
                person.click_at(at);
                person.type_text("300");
                person.press(Key::Enter);
            }
        }
    }

    fn actions(self) -> usize {
        match self {
            Self::Button => 1,
            Self::Typed | Self::List => 2,
            Self::TypedInList => 4,
        }
    }

    fn rate(self) -> f64 {
        match self {
            Self::Button | Self::List => 240.0,
            Self::Typed | Self::TypedInList => 300.0,
        }
    }

    fn sizes(self) -> Vec<Vec2> {
        match self {
            Self::Button | Self::Typed => vec![LAPTOP_AT_200, LAPTOP],
            Self::List | Self::TypedInList => vec![Vec2::new(546.0, 614.0)],
        }
    }
}

fn graph_in_slow_motion(size: Vec2, speed: Speed, is_sure: bool, is_dropped: bool, enters: bool) {
    let folder = TempDir::new().unwrap();
    let (clip, ball, frames) = if is_sure {
        let clip = folder.path().join("throw.mp4");
        demo::write(&clip).unwrap();
        (clip, demo::pixel(0.0), demo::FRAMES)
    } else {
        (lit_ball(&folder), rolled(0), FRAMES)
    };
    let mut person = show(size, &clip, is_dropped);
    speed.choose(&mut person);
    type_length(&mut person);
    let has_asked = if enters {
        person.press(Key::Enter);
        person.click_the_circle_at(ball)
    } else {
        person.click_twice_after_the_length(ball);
        true
    };
    assert_eq!(
        has_asked,
        !(is_sure && enters),
        "or this counts something else"
    );
    person.wait("tracking to end", |p| p.is_tracked());
    assert_eq!(person.session().object().marks.len(), frames);
    assert_eq!(person.session().project().filmed_at, Some(speed.rate()));
    let way = name_of(is_dropped, enters);
    person.tell_actions(&format!("{way}, speed {speed:?}, to graph"), has_asked);
    // Enter saves the question where the program is sure.
    let least = if is_sure && enters { 4 } else { 5 };
    let most = actions(least, is_dropped, enters) + speed.actions();
    assert_eq!(person.did.len(), most, "{:#?}", person.did);
}

/// How many actions a slow-motion clip takes, exactly. The limit of 6 holds for a dropped clip
/// and a speed with a button. That has to be so for every way before a release.
#[test]
fn a_slow_motion_clip_takes_a_few_actions_more() {
    for speed in [Speed::Button, Speed::Typed, Speed::List, Speed::TypedInList] {
        for size in speed.sizes() {
            for (is_dropped, enters) in WAYS {
                graph_in_slow_motion(size, speed, false, is_dropped, enters);
            }
        }
    }
}

/// Nor does it take more where the program is sure, with Enter or without.
#[test]
fn a_slow_motion_clip_of_a_clear_ball_takes_no_more() {
    for speed in [Speed::Button, Speed::Typed] {
        for size in speed.sizes() {
            for (is_dropped, enters) in WAYS {
                graph_in_slow_motion(size, speed, true, is_dropped, enters);
            }
        }
    }
}

/// The board holds each click on the ball as well, so the first answer only asks about the
/// ball. From the file dialog this takes one action more than the limit. That has to be gone
/// before a release.
#[test]
fn clicks_on_a_ball_in_front_of_a_board_follow_the_ball() {
    for (is_dropped, enters) in WAYS {
        for size in [LAPTOP_AT_200, LAPTOP] {
            let folder = TempDir::new().unwrap();
            let mut person = open_to_click(size, &board(&folder), is_dropped, enters);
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
            let way = name_of(is_dropped, enters);
            person.tell_actions(&format!("{way}, ball in front of a disc, to graph"), true);
            let most = actions(6, is_dropped, enters);
            assert_eq!(person.did.len(), most, "{:#?}", person.did);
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
#[test]
fn a_click_that_finds_nothing_and_one_drag_lead_to_a_graph() {
    for (is_dropped, enters) in WAYS {
        let most = actions(5, is_dropped, enters);
        assert!(enters || most <= MOST_ACTIONS);
        for size in [LAPTOP_AT_200, LAPTOP] {
            let folder = TempDir::new().unwrap();
            let mut person = open_to_click(size, &block(&folder), is_dropped, enters);
            person.click_on_video(rolled(0));
            person.wait("an answer", |p| p.session().is_asking());
            let offered = person.session().offered();
            assert_eq!(offered, None, "or this counts something else");
            assert!(person.sees("No clear edge found here."), "at {size}");
            person.drag_on_video(rolled(0), rolled(0) + Point::new(HALF.x, 0.0));
            person.wait("tracking to end", |p| p.is_tracked());
            assert_is_followed(&person);
            let way = name_of(is_dropped, enters);
            let what = format!("{way}, nothing found, then a drag");
            person.tell_actions(&format!("{what}, to graph"), true);
            assert_eq!(person.did.len(), most, "{:#?}", person.did);
            person.click("Parabola");
            person.tell_actions(&format!("{what}, to curve"), true);
        }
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
