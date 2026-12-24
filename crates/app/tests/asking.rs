//! A person who is asked which object was clicked, and how large it is.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Vec2};
use egui_kittest::kittest::Queryable;
use person::sample::{go_to, graph_the_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use std::path::PathBuf;
use tempfile::TempDir;
use tracker_app::model::{Aim, Step, Tool};
use tracker_core::demo;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::Project;
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, encode};

const FRAMES: usize = 24;
const BOARD: Point = Point { x: 320.0, y: 240.0 };
const BALL: f64 = 18.0;

fn rolled(frame: usize) -> Point {
    Point::new(260.0 + 5.0 * frame as f64, 290.0)
}

/// A ball rolling in front of a board that stands out as much as it does.
fn before_a_board(frame: usize) -> Yuv {
    let (width, height, ball) = (640, 480, rolled(frame));
    let mut data: Vec<u8> = (0..width * height)
        .map(|k| Point::new((k % width) as f64 + 0.5, (k / width) as f64 + 0.5))
        .map(|p| match p {
            _ if p.distance(ball) < BALL => 250,
            _ if p.distance(BOARD) < 110.0 => 170,
            _ => 100,
        })
        .collect();
    data.resize(Yuv::byte_len(width, height), 128);
    Yuv::new(width, height, data).unwrap()
}

fn board(folder: &TempDir) -> PathBuf {
    let path = folder.path().join("board.mkv");
    let pictures = (0..FRAMES).map(before_a_board);
    encode(&path, 30.0, Codec::Lossless, None, pictures).unwrap();
    path
}

/// Up to the click on the ball, with a length set.
fn ask<'a>(size: Vec2, folder: &TempDir) -> Person<'a> {
    let mut person = Person::at(size);
    person.drop_file(&board(folder));
    person.wait("the clip to open", |p| p.shows_video());
    person.drag_on_video(Point::new(100.0, 40.0), Point::new(500.0, 40.0));
    person.type_text("1");
    person.press(Key::Enter);
    person.click_on_video(rolled(0));
    person.wait("the outlines", |p| p.session().aim() == Aim::Outline);
    assert!(person.sees("Which outline is the object?"), "at {size}");
    assert!(person.session().object().marks.is_empty());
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
        let mut person = ask(size, &folder);
        let outlines = person.session().outlines().unwrap().to_vec();
        let ball = person.session().outline_at(rolled(0)).unwrap();
        assert!((ball.radius - BALL).abs() < 3.0, "{outlines:?}");
        assert!(outlines.iter().any(|o| o.radius > 80.0), "{outlines:?}");

        person.click_on_video(rolled(0));
        person.wait("tracking to end", |p| p.is_tracked());
        assert_ball_is_followed(&person);
        assert_eq!(person.session().object().marks[&0].radius, ball.radius);
        println!("to the graph: {} {:#?}", person.did.len(), person.did);
        assert!(person.did.len() <= 6, "{:#?}", person.did);
        // The user has just said how large it is.
        assert!(!person.sees("whole object?"));

        let file = folder.path().join("board.motion");
        person.window.state_mut().desk.save_to(file.clone());
        person.wait("saving", |p| !p.session().is_unsaved());
        let saved = Project::open(&file).unwrap();
        assert_eq!(saved.objects[0].marks, person.session().object().marks);

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.session().object().marks.is_empty());
        assert_eq!(person.session().step(), Step::Object);
    }
}

#[test]
fn an_outline_is_chosen_without_a_mouse() {
    let folder = TempDir::new().unwrap();
    let mut person = ask(LAPTOP, &folder);
    person.tab_to("Video. ");
    go_to(&mut person, BOARD, rolled(0));
    person.press(Key::Enter);
    person.wait("tracking to end", |p| p.is_tracked());
    assert_ball_is_followed(&person);
}

#[test]
fn the_object_is_drawn_round_when_no_outline_fits() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        for by_drag in [true, false] {
            let folder = TempDir::new().unwrap();
            let mut person = ask(size, &folder);
            person.click("None of these");
            assert_eq!(person.session().aim(), Aim::Circle);
            for name in ["Click it again", "Mark by hand"] {
                person.find(name);
            }
            let (middle, edge) = (rolled(0), rolled(0) + Point::new(0.0, BALL + 2.0));
            if by_drag {
                person.drag_on_video(middle, edge);
            } else {
                person.click_on_video(middle);
                person.click_on_video(edge);
            }
            person.wait("tracking to end", |p| p.is_tracked());
            assert_ball_is_followed(&person);
            let radius = person.session().object().marks[&0].radius;
            assert!((radius - BALL - 2.0).abs() < 1.5, "{radius} at {size}");
            assert!(!person.sees("whole object?"));
        }
    }
}

#[test]
fn a_size_that_the_program_chose_is_agreed_to_or_taken_back() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let marks = person.session().object().marks.clone();
        assert!(person.sees("round the whole object?"), "at {size}");
        person.click("No, draw it");
        assert!(person.session().object().marks.is_empty());
        let now = (person.session().aim(), person.session().frame());
        assert_eq!(now, (Aim::Circle, 0));
        assert!(!person.sees("round the whole object?"));

        // It was right after all.
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().object().marks, marks);
        person.click("Yes");
        assert!(!person.sees("round the whole object?"), "at {size}");
        assert_eq!(person.session().object().marks, marks);
    }
}

#[test]
fn a_stop_offers_another_click_and_marking_by_hand() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let folder = TempDir::new().unwrap();
        let path = folder.path().join("behind a post.mp4");
        let scene = Scene {
            marking: Scene::default().ball,
            post: Some((240.0, 370.0)),
            ..Scene::default()
        };
        let pictures = (0..demo::FRAMES).map(|frame| {
            let centre = demo::pixel(frame as f64 / 60.0);
            scene.render(Pose { centre, angle: 0.0 }, frame as u64)
        });
        encode(&path, 60.0, Codec::Lossless, None, pictures).unwrap();

        let mut person = Person::at(size);
        person.drop_file(&path);
        person.wait("the clip to open", |p| p.shows_video());
        person.click("Skip");
        person.click_on_video(demo::pixel(0.0));
        person.wait("tracking to stop", |p| p.is_tracked());
        assert!(person.sees("Tracking stopped at"), "at {size}");
        assert!(person.window.query_by_label("Track it").is_none());
        person.find("Mark by hand");
        person.click("Click it again");
        assert_eq!(person.session().aim(), Aim::Object(Tool::Follow));
    }
}

/// Writes down what to do in the real window, for a script to replay there.
#[test]
fn plans() {
    let shots = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots");
    if !shots.exists() {
        return;
    }
    let shots = shots.canonicalize().unwrap();
    for (name, scale) in [("single", 1.0_f32), ("double", 2.0)] {
        let folder = TempDir::new().unwrap();
        let clip = shots.join("board.mkv");
        std::fs::copy(board(&folder), &clip).unwrap();
        let size = Vec2::new(1366.0 / scale, 740.0 / scale);
        let mut person = Person::at(size);
        person.drop_file(&clip);
        person.wait("the clip to open", |p| p.shows_video());
        person.did.clear();
        let note = |person: &mut Person<'_>, what: &str| {
            person.did.push("wait 2".into());
            person.did.push(format!("shot {name}-{what}"));
        };
        person.drag_on_video(Point::new(100.0, 40.0), Point::new(500.0, 40.0));
        person.type_text("1");
        person.press(Key::Enter);
        person.click_on_video(rolled(0));
        person.wait("the outlines", |p| p.session().aim() == Aim::Outline);
        note(&mut person, "1-outlines");
        person.click("None of these");
        note(&mut person, "2-draw");
        person.click_on_video(rolled(0));
        let to = person.on_screen(rolled(0) + Point::new(0.0, BALL + 2.0));
        person.window.event(eframe::egui::Event::PointerMoved(to));
        person.look();
        person.did.push(format!("move {} {}", to.x, to.y));
        note(&mut person, "3-drawing");
        person.click_on_video(rolled(0) + Point::new(0.0, BALL + 2.0));
        person.wait("tracking to end", |p| p.is_tracked());
        note(&mut person, "4-graph");
        let text = person.did.join("\n");
        let head = format!("window 1366 740 {scale} {}", clip.display());
        std::fs::write(
            shots.join(format!("{name}.plan")),
            format!("{head}\n{text}\n"),
        )
        .unwrap();

        let mut person = Person::at(size);
        person.click("Try the sample clip");
        person.wait("the clip to open", |p| p.shows_video());
        person.did.push("wait 6".into());
        person.drag_on_video(tracker_app::native::RULE.0, tracker_app::native::RULE.1);
        person.type_text("1");
        person.press(Key::Enter);
        person.click_on_video(demo::pixel(0.0));
        person.wait("tracking to end", |p| p.is_tracked());
        person.did.push("wait 4".into());
        note(&mut person, "5-size");
        person.click("Show the circle");
        note(&mut person, "6-circle");
        person.click("No, draw it");
        note(&mut person, "7-taken-back");
        let text = person.did.join("\n");
        let head = format!("window 1366 740 {scale}");
        std::fs::write(
            shots.join(format!("{name}-sample.plan")),
            format!("{head}\n{text}\n"),
        )
        .unwrap();
    }
}
