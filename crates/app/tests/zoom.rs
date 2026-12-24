//! A person who looks closer at the video.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Options, PointerButton, Pos2, Rect,
    Role, TouchPhase, Vec2, pos2, vec2,
};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::model::{Aim, Tool};
use tracker_app::native::RULE;
use tracker_core::demo;
use tracker_core::geom::Point;

const IN: &str = "Zoom in";
const OUT: &str = "Zoom out";
const FIT: &str = "Fit the whole picture";

/// Where the whole picture is, with what is out of sight.
fn picture(person: &Person<'_>) -> Rect {
    let is_video = |node: &AccessKitNode<'_>| {
        node.role() == Role::Canvas && node.label().is_some_and(|name| name.starts_with("Video"))
    };
    person.window.get_by(is_video).rect()
}

/// Points on the screen for each pixel of the video.
fn scale(person: &Person<'_>) -> f32 {
    picture(person).width() / person.session().clip.width as f32
}

/// The place in the video at this place on the screen.
fn under(person: &Person<'_>, at: Pos2) -> Point {
    let by = (at - picture(person).min) / scale(person);
    Point::new(by.x.into(), by.y.into())
}

fn turn_wheel(person: &mut Person<'_>, at: Pos2, by: Vec2, source: MouseWheelSource) {
    person.window.event(Event::PointerMoved(at));
    person.window.step();
    person.window.event(Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: by,
        phase: TouchPhase::Move,
        source,
        modifiers: Modifiers::NONE,
    });
    // The wheel is smoothed over a moment.
    person.window.run_steps(60);
}

fn wheel(person: &mut Person<'_>, at: Point, lines: f32) {
    let at = person.on_screen(at);
    turn_wheel(person, at, vec2(0.0, lines), MouseWheelSource::Unknown);
}

fn button(person: &mut Person<'_>, pos: Pos2, button: PointerButton, pressed: bool) {
    person.window.event(Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    });
    person.window.step();
}

fn drag_with(person: &mut Person<'_>, with: PointerButton, from: Pos2, by: Vec2) {
    person.window.event(Event::PointerMoved(from));
    person.window.step();
    button(person, from, with, true);
    for part in [0.3, 0.7, 1.0] {
        person.window.event(Event::PointerMoved(from + by * part));
        person.window.step();
    }
    button(person, from + by, with, false);
    person.look();
}

fn is_up_to_date(person: &Person<'_>) -> bool {
    person.window.state().is_up_to_date()
}

#[test]
fn a_click_lands_on_the_same_pixel_at_every_zoom_and_screen() {
    for dots in [1.0, 1.25, 2.0] {
        let mut person = Person::at(LAPTOP);
        // The same screen, with fewer points on it.
        person.window.set_pixels_per_point(dots);
        person.look();
        let size = person.window.ctx.content_rect().size();
        assert!((size * dots - LAPTOP).length() < 0.1, "{size}");
        open_sample(&mut person);
        person.click("Skip");
        person.click("Mark by hand");
        let fit = scale(&person);
        let mut frame = 0;
        for (lines, at) in [
            (0.0, Point::new(200.25, 300.5)),
            (5.0, Point::new(203.75, 297.125)),
            (12.0, Point::new(204.5, 296.0)),
            (-30.0, Point::new(620.0, 20.5)),
        ] {
            wheel(&mut person, Point::new(203.0, 298.0), lines);
            person.click_on_video(at);
            let mark = person.session().object().marks[&frame];
            let off = mark.pixel.distance(at);
            assert!(off < 0.01, "{off} pixels off after {lines} at {dots}");
            frame = person.session().frame();
            person.wait("the next picture", is_up_to_date);
        }
        assert!(scale(&person) < 0.5 * fit, "it was zoomed out at the end");
        assert_eq!(person.session().object().marks.len(), 4);
    }
}

#[test]
fn the_wheel_and_a_pinch_zoom_at_the_pointer() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        let fit = picture(&person);
        let at = fit.lerp_inside(vec2(0.3, 0.6));
        let held = under(&person, at);
        turn_wheel(&mut person, at, vec2(0.0, 4.0), MouseWheelSource::Unknown);
        let closer = scale(&person);
        assert!(closer > 1.5 * fit.width() / 640.0, "{closer}");
        assert!(under(&person, at).distance(held) < 0.05);
        person.window.event(Event::Zoom(1.5));
        person.look();
        assert!((scale(&person) / closer - 1.5).abs() < 0.01);
        assert!(under(&person, at).distance(held) < 0.05);
        // Far enough out and it stops where all of it can be seen.
        turn_wheel(&mut person, at, vec2(0.0, -60.0), MouseWheelSource::Unknown);
        let least = scale(&person);
        assert!(least > 0.0 && least < 0.5 * closer);
    }
}

/// Two fingers on a trackpad move the picture, as they do everywhere else.
#[test]
fn two_fingers_and_the_other_buttons_move_it_but_not_out_of_sight() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    let fit = picture(&person);
    let at = fit.center();
    let fingers = MouseWheelSource::Trackpad;
    turn_wheel(&mut person, at, vec2(1.0, 1.0), fingers);
    assert_eq!(picture(&person), fit, "there is nothing more to see");

    wheel(&mut person, Point::new(320.0, 240.0), 5.0);
    let before = picture(&person);
    turn_wheel(&mut person, at, vec2(1.0, -1.0), fingers);
    let by = picture(&person).min - before.min;
    assert!((by - vec2(40.0, -40.0)).length() < 1.0, "{by}");
    assert_eq!(picture(&person).size(), before.size());

    for with in [PointerButton::Middle, PointerButton::Secondary] {
        let before = picture(&person);
        drag_with(&mut person, with, at, vec2(30.0, 50.0));
        let by = picture(&person).min - before.min;
        // The first few points only tell a drag from a click.
        assert!((by - vec2(30.0, 50.0)).length() < 20.0, "{by}");
    }
    drag_with(&mut person, PointerButton::Middle, at, vec2(4000.0, 4000.0));
    assert!((picture(&person).min - fit.min).length() < 1.0);
    // None of it drew a line.
    assert_eq!(person.session().line(), None);
}

#[test]
fn drawing_a_length_does_not_move_the_picture() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        let fit = picture(&person);
        // Both ends of the rule are still in sight.
        wheel(&mut person, (RULE.0 + RULE.1) * 0.5, 1.0);
        let zoomed = picture(&person);
        assert!(zoomed.width() > 1.2 * fit.width());
        let (from, to) = (person.on_screen(RULE.0), person.on_screen(RULE.1));
        person.window.event(Event::PointerMoved(from));
        person.window.step();
        button(&mut person, from, PointerButton::Primary, true);
        for part in [0.3, 0.7, 1.0] {
            // A finger on the wheel while the button is down.
            turn_wheel(
                &mut person,
                from.lerp(to, part),
                vec2(0.0, 1.0),
                MouseWheelSource::Unknown,
            );
            assert_eq!(picture(&person), zoomed);
        }
        button(&mut person, to, PointerButton::Primary, false);
        person.look();
        let (a, b) = person.session().line().expect("a line was drawn");
        assert!(a.distance(RULE.0) < 0.01 && b.distance(RULE.1) < 0.01);

        // Its ends can be mended closer up.
        person.type_text("1");
        wheel(&mut person, RULE.1, 5.0);
        let by = vec2(0.0, 5.0 * scale(&person));
        let end = person.on_screen(RULE.1);
        person.drag_slowly(end, end + 10.0 * by);
        let moved = person.session().line().unwrap().1;
        let far = moved.distance(RULE.1);
        assert!(
            (far - 50.0).abs() < 8.0 / f64::from(scale(&person)),
            "{far}"
        );
    }
}

#[test]
fn buttons_and_keys_zoom_and_fit_brings_all_of_it_back() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        open_sample(&mut person);
        let fit = picture(&person);
        let is_off = |person: &Person<'_>| {
            let node = person.window.get_by_label(FIT);
            node.accesskit_node().is_disabled()
        };
        assert!(is_off(&person));
        person.click(IN);
        person.click(IN);
        assert!(picture(&person).width() > 1.4 * fit.width());
        person.click(FIT);
        assert_eq!(picture(&person), fit);
        person.click(OUT);
        assert!(picture(&person).width() < 0.9 * fit.width());
        person.press(Key::Num0);
        assert_eq!(picture(&person), fit);

        for key in [Key::Plus, Key::Equals] {
            let before = scale(&person);
            person.press(key);
            assert!(scale(&person) > 1.1 * before);
        }
        person.press(Key::Minus);
        person.press(Key::Minus);
        assert_eq!(picture(&person), fit);
        // Beside the buttons, and not on the picture.
        for name in [IN, OUT] {
            assert!(!fit.contains(person.find(name)));
        }

        // Twice on what is around the picture. Each click takes a second here.
        let slow = |o: &mut Options| o.input_options.max_double_click_delay = 4.0;
        person.window.ctx.options_mut(slow);
        person.click(OUT);
        let beside = picture(&person).left_top() - vec2(3.0, 3.0);
        person.window.run_steps(40);
        person.click_at(beside);
        person.click_at(beside);
        assert_eq!(picture(&person), fit);
    }
}

#[test]
fn a_number_with_a_minus_or_a_nought_is_only_typed() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.drag_on_video(RULE.0, RULE.1);
    let fit = picture(&person);
    for (key, text) in [(Key::Num1, "1"), (Key::Num0, "0"), (Key::Minus, "-")] {
        person.window.key_press(key);
        person.type_text(text);
    }
    assert_eq!(person.session().length_text, "10-");
    assert_eq!(picture(&person), fit);
}

/// Marking closer up, the object soon leaves what can be seen.
#[test]
fn the_picture_follows_the_object_from_frame_to_frame() {
    let mut person = Person::at(LAPTOP_AT_200);
    graph_the_sample(&mut person);
    person.press(Key::Home);
    person.wait("its picture", is_up_to_date);
    for _ in 0..6 {
        person.press(Key::Plus);
    }
    let beside = person.window.get_by_label(IN).rect();
    for _ in 0..6 {
        person.press_with(Modifiers::SHIFT, Key::ArrowRight);
        person.wait("its picture", is_up_to_date);
        let session = person.session();
        let at = session.object().marks[&session.frame()].pixel;
        let at = person.on_screen(at);
        let window = person.window.ctx.content_rect();
        assert!(window.contains(at) && at.x < beside.left(), "{at}");
    }
}

#[test]
fn a_drag_moves_a_picture_that_is_not_being_drawn_on() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.press(Key::Plus);
    person.press(Key::Plus);
    let before = picture(&person);
    let at = person.on_screen(Point::new(320.0, 30.0));
    let at = pos2(at.x, at.y.max(200.0));
    drag_with(&mut person, PointerButton::Primary, at, vec2(-40.0, 0.0));
    let by = picture(&person).min - before.min;
    assert!(
        (by - vec2(-40.0, 0.0)).length() < 20.0 && by.x < 0.0,
        "{by}"
    );
    let zero = person.session().project().zero().place;
    assert!(zero.distance(demo::pixel(0.0)) < 1.0, "the axes stayed");
}

/// No mouse at all.
#[test]
fn the_cross_takes_finer_steps_closer_up_and_stays_in_sight() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Skip");
    person.click("Mark by hand");
    assert_eq!(person.session().aim(), Aim::Object(Tool::Mark));
    let fit = scale(&person);
    person.tab_to("Video. ");
    for _ in 0..4 {
        person.press(Key::Plus);
    }
    let times = f64::from(scale(&person) / fit);
    assert!(times > 2.0);
    for _ in 0..9 {
        person.press_with(Modifiers::SHIFT, Key::ArrowRight);
    }
    for _ in 0..45 {
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
    }
    let at = Point::new(320.0 + 90.0 / times, 240.0 + 450.0 / times);
    let seen = person.on_screen(at);
    assert!(person.window.ctx.content_rect().contains(seen), "{seen}");
    person.press(Key::Enter);
    let mark = person.session().object().marks[&0].pixel;
    assert!(mark.distance(at) < 0.05, "{mark:?} and not {at:?}");
}
