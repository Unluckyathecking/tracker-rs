//! A person who draws on the video.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Color32, Key, Modifiers, Role, Shape, Theme, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{go_to, graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use tracker_core::drawing::{Colour, Drawing, Figure, When};
use tracker_core::film::Film;
use tracker_core::geom::Point;
use tracker_core::project::{ClipRange, Project};
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, Picture, Stop, Video, encode};

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];
const A: Point = Point::new(150.0, 150.0);
const B: Point = Point::new(350.0, 250.0);
const MIDDLE: Point = Point::new(320.0, 240.0);

fn take(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("annotation");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("drawings"));
}

fn begin(size: Vec2) -> Person<'static> {
    let mut person = Person::at(size);
    open_sample(&mut person);
    take(&mut person);
    person
}

fn drawings(person: &Person<'_>) -> Vec<Drawing> {
    let tools = &person.session().project().tools;
    tools.get("drawings").map_or(Vec::new(), |part| {
        serde_json::from_value(part["all"].clone()).unwrap()
    })
}

fn only(person: &Person<'_>) -> Drawing {
    let mut all = drawings(person);
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0)
}

/// Scroll to a control in the panel, as a hand does, and click it.
fn click(person: &mut Person<'_>, name: &str) {
    person.window.get_by_label(name).scroll_to_me();
    person.look();
    person.click(name);
}

/// Put a number in one of the two boxes, and leave the keyboard there.
fn type_frame(person: &mut Person<'_>, name: &str, typed: &str) {
    let is_box = |node: &egui_kittest::kittest::AccessKitNode<'_>| {
        node.role() == Role::TextInput
            && node
                .labelled_by()
                .any(|l| l.value().as_deref() == Some(name))
    };
    person.window.get_by(is_box).scroll_to_me();
    person.look();
    let at = person.window.get_by(is_box).rect().center();
    person.click_at(at);
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text(typed);
}

fn show(person: &mut Person<'_>, frame: usize) {
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().show(frame);
    person.wait("the picture", |p| p.window.state().is_up_to_date());
}

fn is_near(at: Point, to: Point) {
    assert!(at.distance(to) < 2.0, "{at:?} for {to:?}");
}

/// Whether something is drawn in this colour, wherever it is on the video.
fn paints(person: &Person<'_>, colour: Colour, strength: f32) -> bool {
    let [r, g, b] = colour.rgb();
    let ink = Color32::from_rgb(r, g, b).gamma_multiply(strength);
    let shapes = &person.window.output().shapes;
    shapes.iter().any(|clipped| match &clipped.shape {
        Shape::Path(path) => path.stroke.color == eframe::epaint::ColorMode::Solid(ink),
        Shape::LineSegment { stroke, .. } => stroke.color == ink,
        _ => false,
    })
}

#[test]
fn each_kind_is_drawn_with_the_mouse() {
    for size in SIZES {
        let mut person = begin(size);
        assert!(person.sees("nothing is measured from them"));
        assert!(person.sees("Tape measure") && person.sees("Protractor"));
        for (n, name) in ["Line", "Arrow", "Ellipse", "Rectangle"].iter().enumerate() {
            click(&mut person, name);
            let down = Point::new(0.0, 45.0 * n as f64);
            person.drag_on_video(A + down, B + down);
            let all = drawings(&person);
            assert_eq!(all.len(), n + 1, "{name} at {size}");
            let last = &all[n];
            is_near(last.figure.places()[0], A + down);
            is_near(last.figure.places()[1], B + down);
            assert_eq!(last.when, When::WholeClip);
            let is_right = match last.figure {
                Figure::Line { .. } => n == 0,
                Figure::Arrow { .. } => n == 1,
                Figure::Ellipse { .. } => n == 2,
                Figure::Rectangle { .. } => n == 3,
                Figure::Text { .. } => false,
            };
            assert!(is_right, "{last:?}");
        }
        click(&mut person, "Text");
        person.click_on_video(Point::new(400.0, 60.0));
        person.type_text("ramp, 20°");
        person.press(Key::Enter);
        let all = drawings(&person);
        assert_eq!(all[4].figure.words(), Some("ramp, 20°"));
        is_near(all[4].figure.places()[0], Point::new(400.0, 60.0));
        // Each was one step.
        for left in (0..5).rev() {
            person.press_with(Modifiers::COMMAND, Key::Z);
            assert_eq!(drawings(&person).len(), left);
        }
    }
}

#[test]
fn two_clicks_draw_as_well_as_a_drag() {
    let mut person = begin(LAPTOP_AT_200);
    person.click_on_video(A);
    assert!(person.sees("Click where the arrow should point."));
    // The second half of a double click is a slip.
    person.click_on_video(A);
    assert!(drawings(&person).is_empty());
    person.click_on_video(B);
    let arrow = only(&person);
    is_near(arrow.figure.places()[1], B);
    // Leaving forgets half of one.
    person.click_on_video(Point::new(100.0, 400.0));
    person.press(Key::Escape);
    assert_eq!(drawings(&person), [arrow]);
}

#[test]
fn a_drawing_is_moved_and_changed_by_its_handles() {
    for size in SIZES {
        let mut person = begin(size);
        person.drag_on_video(A, B);
        click(&mut person, "Move");
        let to = Point::new(420.0, 180.0);
        person.drag_on_video(B, to);
        let arrow = only(&person);
        is_near(arrow.figure.places()[0], A);
        is_near(arrow.figure.places()[1], to);
        let middle = (arrow.figure.places()[0] + arrow.figure.places()[1]) * 0.5;
        let by = Point::new(40.0, 60.0);
        person.drag_on_video(middle, middle + by);
        is_near(only(&person).figure.places()[0], A + by);
        is_near(only(&person).figure.places()[1], to + by);
        // Each drag was one step.
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(only(&person), arrow, "at {size}");
        person.press_with(Modifiers::COMMAND, Key::Z);
        is_near(only(&person).figure.places()[1], B);

        // Any corner of a shape can be taken.
        click(&mut person, "Rectangle");
        let (c, d) = (Point::new(100.0, 300.0), Point::new(300.0, 420.0));
        person.drag_on_video(c, d);
        click(&mut person, "Move");
        person.drag_on_video(Point::new(d.x, c.y), Point::new(400.0, 270.0));
        let all = drawings(&person);
        is_near(all[1].figure.places()[0], Point::new(100.0, 270.0));
        is_near(all[1].figure.places()[1], Point::new(400.0, 420.0));
        // And no more than the edge of the picture.
        let middle = Point::new(250.0, 345.0);
        person.drag_on_video(middle, Point::new(1.0, 345.0));
        let all = drawings(&person);
        is_near(all[1].figure.places()[0], Point::new(0.0, 270.0));
        is_near(all[1].figure.places()[1], Point::new(300.0, 420.0));
    }
}

#[test]
fn a_click_on_a_drawing_chooses_it() {
    let mut person = begin(LAPTOP);
    person.drag_on_video(A, B);
    let far = Point::new(100.0, 400.0);
    person.drag_on_video(far, Point::new(300.0, 400.0));
    assert!(person.window.query_by_label("Delete Arrow 2").is_some());
    click(&mut person, "Move");
    let on_first = A + (B - A) * 0.3;
    person.click_on_video(on_first);
    assert!(person.window.query_by_label("Delete Arrow 1").is_some());
    click(&mut person, "Green");
    let all = drawings(&person);
    assert_eq!(
        (all[0].colour, all[1].colour),
        (Colour::Green, Colour::Yellow)
    );
    // It can be dragged by its line, and that is one step.
    let by = Point::new(30.0, 20.0);
    person.drag_on_video(on_first, on_first + by);
    is_near(drawings(&person)[0].figure.places()[0], A + by);
    is_near(drawings(&person)[0].figure.places()[1], B + by);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(drawings(&person), all);
    // Who has just picked what to draw means to draw it, also where something is.
    click(&mut person, "Arrow");
    person.click_on_video(on_first);
    person.click_on_video(far);
    assert_eq!(drawings(&person).len(), 3);
    // Words are chosen by a click on any part of them, and never covered by others.
    click(&mut person, "Text");
    person.click_on_video(Point::new(400.0, 60.0));
    person.type_text("the ball lands here");
    person.press(Key::Enter);
    click(&mut person, "Move");
    for _ in 0..2 {
        person.click_on_video(Point::new(460.0, 60.0));
        assert!(person.window.query_by_label("Delete Text 4").is_some());
    }
    assert_eq!(drawings(&person).len(), 4);
    click(&mut person, "Text");
    person.click_on_video(B);
    person.type_text("here");
    person.press(Key::Enter);
    assert_eq!(drawings(&person)[4].figure.words(), Some("here"));
}

#[test]
fn words_are_kept_when_something_else_is_clicked_and_can_be_changed() {
    for size in SIZES {
        let mut person = begin(size);
        click(&mut person, "Text");
        person.click_on_video(A);
        // Nothing was typed, so it is only put elsewhere.
        person.click_on_video(B);
        person.type_text("start");
        person.click_on_video(Point::new(100.0, 400.0));
        let text = only(&person);
        assert_eq!(text.figure.words(), Some("start"));
        is_near(text.figure.places()[0], B);
        person.type_text("end");
        person.press(Key::Escape);
        assert_eq!(drawings(&person)[1].figure.words(), Some("end"));
        take(&mut person);
        click(&mut person, "Text 1 “start”: the whole clip");
        click(&mut person, "Words");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text(&"x".repeat(200));
        person.press(Key::Enter);
        let words = drawings(&person)[0].figure.words().unwrap().to_owned();
        assert_eq!(words, "x".repeat(60));
        // No words at all are refused, and the old ones stay.
        click(&mut person, "Words");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.press(Key::Backspace);
        person.press(Key::Enter);
        assert!(person.sees("Type some words"), "at {size}");
        assert_eq!(drawings(&person)[0].figure.words(), Some(&words[..]));
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(drawings(&person)[0].figure.words(), Some("start"));
    }
}

#[test]
fn it_is_plain_which_frames_show_a_drawing() {
    for size in SIZES {
        let mut person = begin(size);
        person.drag_on_video(A, B);
        let shows = |person: &Person<'_>| paints(person, Colour::Yellow, 1.0);
        let go = |person: &mut Person<'_>, frame: usize| {
            person
                .window
                .state_mut()
                .desk
                .session_mut()
                .unwrap()
                .show(frame);
            person.wait("the picture", |p| p.window.state().is_up_to_date());
        };
        go(&mut person, 10);
        assert!(shows(&person));
        click(&mut person, "Only this frame");
        let frames = |first, last| When::Frames { first, last };
        assert_eq!(only(&person).when, frames(10, 10));
        assert!(shows(&person));
        assert!(
            person
                .window
                .query_by_label("Arrow 1: only frame 10")
                .is_some()
        );
        go(&mut person, 20);
        assert!(!shows(&person), "at {size}");
        assert!(person.window.query_by_label("Only frame 10").is_some());
        assert!(person.sees("It is not in frame 20"));
        click(&mut person, "From one frame to another");
        let last = person.session().clip.last();
        assert_eq!(only(&person).when, frames(20, last));
        go(&mut person, 25);
        click(&mut person, "End at this frame");
        assert_eq!(only(&person).when, frames(20, 25));
        assert!(shows(&person));
        go(&mut person, 26);
        assert!(!shows(&person));
        // Both boxes can be wrong for as long as only one has been typed in.
        for (name, typed) in [("First frame", "30"), ("Last frame", "35")] {
            type_frame(&mut person, name, typed);
            person.press(Key::Tab);
        }
        assert_eq!(only(&person).when, frames(30, 35), "at {size}");
        click(&mut person, "Go to frame 30");
        assert_eq!(person.session().frame(), 30);
        click(&mut person, "The whole clip");
        assert_eq!(only(&person).when, When::WholeClip);
        go(&mut person, 0);
        assert!(shows(&person));
    }
}

/// No mouse at all.
#[test]
fn everything_can_be_done_with_the_keyboard() {
    for size in SIZES {
        let mut person = begin(size);
        person.tab_to("Video. ");
        go_to(&mut person, MIDDLE, A);
        person.press(Key::Enter);
        go_to(&mut person, A, B);
        person.press(Key::Enter);
        is_near(only(&person).figure.places()[1], B);
        person.tab_to("Move");
        person.press(Key::Space);
        person.tab_to("Arrow 1, end");
        for _ in 0..5 {
            person.press_with(Modifiers::SHIFT, Key::ArrowRight);
        }
        is_near(only(&person).figure.places()[1], B + Point::new(50.0, 0.0));
        person.tab_to("Arrow 1, middle");
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
        is_near(only(&person).figure.places()[0], A + Point::new(0.0, 10.0));
        person.tab_to("Blue");
        person.press(Key::Space);
        assert_eq!(only(&person).colour, Colour::Blue);
        person.tab_to("Only this frame");
        person.press(Key::Space);
        assert_eq!(only(&person).when, When::Frames { first: 0, last: 0 });
        person.tab_to("Text");
        person.press(Key::Enter);
        person.tab_to("Video. ");
        person.press(Key::Enter);
        person.type_text("ramp");
        person.press(Key::Enter);
        assert_eq!(drawings(&person)[1].figure.words(), Some("ramp"));
        person.tab_to("Move");
        person.press(Key::Space);
        person.tab_to("Text 2, place");
        person.press(Key::Delete);
        assert_eq!(only(&person).number, 1);
        person.tab_to("Arrow 1: only frame 0");
        person.press(Key::Enter);
        person.tab_to("Delete Arrow 1");
        person.press(Key::Enter);
        assert!(drawings(&person).is_empty(), "at {size}");
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
    }
}

/// The keys mean the letters while something is typed, and nothing behind a dialog.
#[test]
fn delete_takes_away_only_what_is_meant() {
    let mut person = begin(LAPTOP);
    click(&mut person, "Text");
    person.click_on_video(A);
    person.type_text("ramp");
    person.press(Key::Enter);
    click(&mut person, "Words");
    person.press(Key::End);
    person.press(Key::Backspace);
    person.press(Key::Enter);
    assert_eq!(only(&person).figure.words(), Some("ram"));
    person.press_with(Modifiers::COMMAND, Key::T);
    person.press(Key::Tab);
    person.press(Key::Delete);
    person.press(Key::Escape);
    assert_eq!(drawings(&person).len(), 1);
    person.press(Key::Delete);
    assert!(drawings(&person).is_empty());
}

#[test]
fn drawings_stay_when_the_tool_is_left_and_get_faint_while_an_object_is_clicked() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take(&mut person);
    person.drag_on_video(A, B);
    person.press(Key::Escape);
    assert!(paints(&person, Colour::Yellow, 1.0));
    person.click("Move point");
    assert!(!paints(&person, Colour::Yellow, 1.0));
    assert!(paints(&person, Colour::Yellow, 0.5));
}

#[test]
fn drawings_are_saved_with_the_project() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.motion");
    let mut person = begin(LAPTOP);
    person.drag_on_video(A, B);
    click(&mut person, "Text");
    person.click_on_video(Point::new(100.0, 400.0));
    person.type_text("<b>ramp</b> & 20°");
    person.press(Key::Enter);
    let drawn = drawings(&person);
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let mut later = Person::at(LAPTOP_AT_200);
    later.drop_file(&file);
    later.wait("the project", |p| p.shows_video());
    assert_eq!(drawings(&later), drawn);
    assert!(paints(&later, Colour::Yellow, 1.0));
    assert_eq!(later.session().drawings(), drawn);
}

/// Anybody may have changed the file, or it is from a newer version.
#[test]
fn damaged_drawings_are_refused_and_kept() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.motion");
    let mut person = begin(LAPTOP);
    person.drag_on_video(A, B);
    person.session().project().save(&file).unwrap();
    let sound = std::fs::read_to_string(&file).unwrap();
    let swap = |old: &str, new: &str| {
        let damaged = sound.replacen(old, new, 1);
        assert_ne!(damaged, sound, "{old}");
        damaged
    };
    for (damaged, why) in [
        (swap("\"number\":1", "\"number\":0"), "make no sense"),
        (
            swap("\"whole_clip\"", "{\"frames\":{\"first\":9,\"last\":3}}"),
            "make no sense",
        ),
        (swap("\"yellow\"", "\"gold\""), "newer version"),
        (swap("\"arrow\"", "\"spiral\""), "newer version"),
    ] {
        std::fs::write(&file, damaged).unwrap();
        let mut later = Person::at(LAPTOP_AT_200);
        later.drop_file(&file);
        later.wait("the project", |p| p.shows_video());
        let before = later.session().project().clone();
        assert!(!paints(&later, Colour::Yellow, 1.0));
        assert!(later.session().drawings().is_empty());
        later.click("Tools");
        later.type_text("annotation");
        assert!(later.sees(why), "{why}");
        later.press(Key::Enter);
        assert_eq!(later.session().in_hand(), None);
        assert_eq!(later.session().project(), &before);
    }
}

/// Enter takes the first tool of the list. These words are in what this one says of itself.
#[test]
fn words_that_lead_to_other_tools_still_do() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    for (word, key) in [
        ("arrows", "arrows"),
        ("arrow", "arrows"),
        ("video", "film"),
        ("video with", "film"),
        ("with", "film"),
        ("line", "any_graph"),
        ("draw", "drawings"),
        ("text", "drawings"),
        ("note", "drawings"),
    ] {
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text(word);
        person.press(Key::Enter);
        assert_eq!(person.session().in_hand(), Some(key), "{word}");
        person.press(Key::Escape);
    }
}

/// A teacher may want to explain a clip in which nothing is followed.
#[test]
fn a_clip_with_drawings_only_can_be_saved_as_a_video() {
    let mut person = begin(LAPTOP);
    let can_save = |person: &mut Person<'_>| {
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("mp4");
        let button = person.window.get_by_label("Video with the track");
        let can = !button.accesskit_node().is_disabled();
        person.press(Key::Escape);
        can
    };
    assert!(!can_save(&mut person));
    person.drag_on_video(A, B);
    assert!(can_save(&mut person));
}

/// The panel can be read in both looks, and nothing in it is wider than it.
#[test]
fn the_panel_fits_in_the_light_and_the_dark_look() {
    for theme in [Theme::Light, Theme::Dark] {
        for size in SIZES {
            let mut person = begin(size);
            person.window.ctx.set_theme(theme);
            person.drag_on_video(A, B);
            click(&mut person, "From one frame to another");
            let all = person.window.ctx.content_rect();
            for name in [
                "Line",
                "Move",
                "Text",
                "Pink",
                "The whole clip",
                "Begin at this frame",
                "End at this frame",
                "Delete Arrow 1",
            ] {
                let rect = person.window.get_by_label(name).rect();
                assert!(rect.right() <= all.right(), "{name} at {size}: {rect:?}");
                assert!(rect.height() < 45.0, "{name} at {size}: {rect:?}");
            }
        }
    }
}

/// As a teacher draws the forces on a ball.
#[test]
fn several_arrows_can_start_from_one_place() {
    let ends = [B, Point::new(150.0, 400.0), Point::new(450.0, 100.0)];
    for size in SIZES {
        let mut person = begin(size);
        // From where the last one began, then where it ended, and then its middle.
        for to in ends {
            person.drag_on_video(A, to);
        }
        person.drag_on_video(ends[2], MIDDLE);
        person.drag_on_video((ends[2] + MIDDLE) * 0.5, Point::new(500.0, 400.0));
        let all = drawings(&person);
        assert_eq!(all.len(), 5, "at {size}");
        for (arrow, to) in all.iter().zip(ends) {
            is_near(arrow.figure.places()[0], A);
            is_near(arrow.figure.places()[1], to);
        }

        let mut person = begin(size);
        person.tab_to("Video. ");
        let mut from = MIDDLE;
        for to in [B, Point::new(150.0, 300.0)] {
            go_to(&mut person, from, A);
            person.press(Key::Enter);
            go_to(&mut person, A, to);
            person.press(Key::Enter);
            from = to;
        }
        let all = drawings(&person);
        assert_eq!(all.len(), 2, "keyboard at {size}");
        assert!(all.iter().all(|a| a.figure.places()[0].distance(A) < 2.0));
    }
}

#[test]
fn a_number_that_was_just_typed_counts_for_the_buttons_beside_it() {
    for size in SIZES {
        let mut person = begin(size);
        person.drag_on_video(A, B);
        click(&mut person, "From one frame to another");
        let before = only(&person);
        show(&mut person, 10);
        type_frame(&mut person, "Last frame", "25");
        click(&mut person, "Begin at this frame");
        let frames = |first, last| When::Frames { first, last };
        assert_eq!(only(&person).when, frames(10, 25), "at {size}");
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(only(&person), before, "one step at {size}");
        // And with the keyboard.
        show(&mut person, 30);
        type_frame(&mut person, "First frame", "5");
        person.tab_to("End at this frame");
        person.press(Key::Space);
        assert_eq!(only(&person).when, frames(5, 30), "at {size}");
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(only(&person), before, "one step at {size}");
    }
}

#[test]
fn words_that_are_still_being_typed_are_saved() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a.motion");
    let mut person = begin(LAPTOP);
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let saved = |file: &std::path::Path| {
        let project = Project::open(file).unwrap();
        project.tools["drawings"]["all"].to_string()
    };
    click(&mut person, "Text");
    person.click_on_video(A);
    person.type_text("ra");
    person.type_text("mp");
    assert!(person.session().is_unsaved());
    person.press_with(Modifiers::COMMAND, Key::S);
    person.wait("saving", |p| !p.session().is_unsaved());
    assert!(saved(&file).contains("\"ramp\""));
    // The typing goes on, and is one step.
    person.type_text(", 20°");
    person.press(Key::Enter);
    assert_eq!(only(&person).figure.words(), Some("ramp, 20°"));
    click(&mut person, "Words");
    person.press(Key::End);
    person.type_text("!");
    person.press_with(Modifiers::COMMAND, Key::S);
    person.wait("saving", |p| !p.session().is_unsaved());
    assert!(saved(&file).contains("ramp, 20°!"));
    // Closing asks about words that are not saved.
    person.type_text("!");
    person.window.state_mut().desk.quit();
    person.look();
    assert!(person.window.state().desk.leaving().is_some());
}

#[test]
fn a_new_text_is_one_step_to_undo() {
    let mut person = begin(LAPTOP);
    click(&mut person, "Text");
    person.click_on_video(A);
    for letter in ["r", "a", "m", "p"] {
        person.type_text(letter);
    }
    person.press(Key::Enter);
    assert_eq!(only(&person).figure.words(), Some("ramp"));
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(drawings(&person).is_empty());
}

#[test]
fn a_full_clip_is_told_at_the_first_click() {
    for size in SIZES {
        let mut person = begin(size);
        person.drag_on_video(A, B);
        let one = serde_json::to_value(only(&person)).unwrap();
        let all = (1..=50).map(|number| {
            let mut one = one.clone();
            one["number"] = number.into();
            one
        });
        let part = serde_json::json!({ "all": all.collect::<Vec<_>>() });
        let desk = &mut person.window.state_mut().desk;
        let session = desk.session_mut().unwrap();
        session.set_part("drawings", "drawing", &part).unwrap();
        person.look();
        for kind in ["Text", "Arrow"] {
            click(&mut person, kind);
            assert!(!person.sees("no room for more"));
            person.click_on_video(Point::new(100.0, 400.0));
            assert!(person.sees("no room for more"), "{kind} at {size}");
            assert!(person.window.query_by_label("New words").is_none());
        }
        assert_eq!(drawings(&person).len(), 50);
    }
}

#[test]
fn the_delete_key_spares_a_drawing_that_is_not_on_show() {
    let mut person = begin(LAPTOP);
    person.drag_on_video(A, B);
    click(&mut person, "Only this frame");
    show(&mut person, 5);
    person.press(Key::Delete);
    person.press(Key::Backspace);
    assert_eq!(drawings(&person).len(), 1);
    click(&mut person, "Delete Arrow 1");
    assert!(drawings(&person).is_empty());
}

/// The dark plate under words, in pixels of the video: its top left corner and its height.
fn plate_in_window(person: &Person<'_>) -> (Point, f64) {
    let shapes = &person.window.output().shapes;
    let plate = shapes.iter().find_map(|clipped| match &clipped.shape {
        Shape::Rect(rect) if rect.fill == Color32::from_black_alpha(190) => Some(rect.rect),
        _ => None,
    });
    let plate = plate.expect("words are on show");
    let zero = person.on_screen(Point::default());
    let scale = f64::from(person.on_screen(Point::new(1.0, 0.0)).x - zero.x);
    let corner = (plate.min - zero) / scale as f32;
    let corner = Point::new(f64::from(corner.x), f64::from(corner.y));
    (corner, f64::from(plate.height()) / scale)
}

/// The same in a film of the first frame.
fn plate_in_film(person: &Person<'_>, video: &Video, to: &std::path::Path) -> (Point, f64) {
    let film = Film {
        project: person.session().project().clone(),
        tracks: Vec::new(),
        range: ClipRange {
            start: 0,
            end: 0,
            step: std::num::NonZeroUsize::MIN,
        },
        ring: [0; 3],
        axes: false,
        words: false,
        drawings: person.session().drawings().to_vec(),
    };
    film.write(video, to, &Stop::default(), |_| {}).unwrap();
    let full = Picture::Rgba {
        max_width: usize::MAX,
    };
    let mut frames = Video::open(to).unwrap().frames(0, full).unwrap();
    let frame = frames.next().unwrap().unwrap();
    let is_dark = |x: usize, y: usize| {
        let start = 4 * (y * frame.width + x);
        frame.data[start..start + 3].iter().all(|c| *c < 120)
    };
    // The plate has some room without letters at its left.
    let dark = (0..frame.width * frame.height).map(|n| (n % frame.width, n / frame.width));
    let dark: Vec<_> = dark.filter(|&(x, y)| is_dark(x, y)).collect();
    let left = dark.iter().map(|at| at.0).min().unwrap();
    let rows = dark.iter().filter(|at| at.0 == left + 1).map(|at| at.1);
    let (top, end) = (rows.clone().min().unwrap(), rows.max().unwrap() + 1);
    (Point::new(left as f64, top as f64), (end - top) as f64)
}

#[test]
fn words_are_as_large_in_the_window_as_in_the_film() {
    let folder = tempfile::tempdir().unwrap();
    for (width, height) in [(320, 240), (640, 480), (1280, 960)] {
        let scene = Scene {
            width,
            height,
            background: [220.0, 128.0, 128.0],
            texture: 0.0,
            radius: 1.0,
            ..Scene::default()
        };
        let pose = Pose {
            centre: Point::new(-50.0, -50.0),
            angle: 0.0,
        };
        let file = folder.path().join(format!("{width}.mp4"));
        let pictures = (0..5).map(|n| scene.render(pose, n));
        encode(&file, 30.0, Codec::Mpeg4 { quality: 2 }, None, pictures).unwrap();
        let video = Video::open(&file).unwrap();
        for size in [LAPTOP, Vec2::new(2560.0, 1440.0)] {
            let mut person = Person::at(size);
            person.drop_file(&file);
            person.wait("the clip", |p| p.shows_video());
            take(&mut person);
            click(&mut person, "Text");
            person.click_on_video(Point::new(0.3 * width as f64, 0.5 * height as f64));
            person.type_text("ramp");
            person.press(Key::Enter);
            let (at, high) = plate_in_window(&person);
            let to = folder.path().join("film.mp4");
            let (film_at, film_high) = plate_in_film(&person, &video, &to);
            let what = format!("{width} at {size}: {at:?} {high}, film {film_at:?} {film_high}");
            assert!(at.distance(film_at) < 2.0, "{what}");
            assert!((high - film_high).abs() < 1.5, "{what}");
        }
    }
}
