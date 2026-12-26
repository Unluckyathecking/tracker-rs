//! Looking through the places near where the object was lost.

use super::*;
use eframe::egui::{Color32, Event, PointerButton, Pos2, Rect, Shape};
use egui_kittest::kittest::NodeT;
use gap::MISSING;
use graph::{graph_rect, shapes};
use stuck::{BALL, START, click_the_ball, person_at_start};

/// Lost after these three, which are to be checked.
const LAST: [usize; 3] = [START + 1, START + 2, START + 3];

fn person_who_lost_it<'a>(size: Vec2) -> Person<'a> {
    let mut person = person_at_start(size, &[Ok(4)]);
    click_the_ball(&mut person);
    assert_eq!(person.session().to_check(), LAST);
    person
}

fn see_picture(person: &mut Person<'_>) {
    person.wait("its picture", |p| p.window.state().is_up_to_date());
}

/// There is no quicker way, as nobody can judge a place without looking at it.
pub fn confirm_all(person: &mut Person<'_>) {
    person.click("Next place to check");
    for _ in person.session().to_check() {
        see_picture(person);
        person.click("This is right");
    }
    assert!(person.session().to_check().is_empty());
}

/// The places still to check, and the frame on show.
fn left(person: &Person<'_>) -> (Vec<usize>, usize) {
    let session = person.session();
    (session.to_check(), session.frame())
}

#[test]
fn one_click_keeps_moves_or_removes_a_place() {
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = person_who_lost_it(size);
        assert!(person.sees(
            "Check the last 3 places before this. Some may be wrong, and the uncertainty does not allow for that."
        ));
        person.click("Next place to check");
        see_picture(&mut person);
        assert_eq!(left(&person), (LAST.to_vec(), LAST[0]), "at {size}");
        assert!(person.sees("Is the ring on the middle of the object?"));
        // The last button of the row, which goes on below in a narrow window.
        person.find("Remove these and mark by hand");
        person.click("This is right");
        see_picture(&mut person);
        assert_eq!(left(&person), (LAST[1..].to_vec(), LAST[1]), "at {size}");
        person.click("Move");
        person.click_on_video(BALL);
        see_picture(&mut person);
        assert_eq!(left(&person), (LAST[2..].to_vec(), LAST[2]), "at {size}");
        person.click("Remove");
        assert!(left(&person).0.is_empty(), "at {size}");
        let marks = &person.session().object().marks;
        assert!(marks[&LAST[1]].run.is_none() && !marks.contains_key(&LAST[2]));
        assert!(
            person
                .window
                .query_by_label("Next place to check")
                .is_none()
        );
    }
}

/// With every picture seen before, so that the next one is there at once.
fn person_at_the_first_place<'a>() -> Person<'a> {
    let mut person = person_who_lost_it(LAPTOP);
    for _ in 0..=LAST.len() {
        person.click("Next place to check");
        see_picture(&mut person);
    }
    assert_eq!(left(&person), (LAST.to_vec(), LAST[0]));
    person
}

/// Nobody has looked at the next place when the second press comes.
#[test]
fn a_double_click_or_a_held_key_settles_one_place_only() {
    let one_less = (LAST[1..].to_vec(), LAST[1]);
    for name in ["This is right", "Remove"] {
        let mut person = person_at_the_first_place();
        let at = person.find(name);
        person.double_click(at);
        assert_eq!(left(&person), one_less, "{name}, twice");
        person.click(name);
        assert_eq!(left(&person).0, LAST[2..], "{name}, after a look");

        let mut person = person_at_the_first_place();
        person.tab_to(name);
        person.hold(Key::Enter);
        assert_eq!(left(&person), one_less, "{name}, held");
        // The keyboard is still there, though one place less is in the list.
        person.press(Key::Enter);
        assert_eq!(left(&person).0, LAST[2..], "{name}, pressed again");
    }
    let mut person = person_at_the_first_place();
    person.click("Move");
    let ball = person.on_screen(BALL);
    person.double_click(ball);
    assert_eq!(left(&person), one_less, "moved, twice");

    // The places before this one are not among those it speaks of.
    let mut person = person_at_the_first_place();
    person.click("Next place to check");
    see_picture(&mut person);
    let at = person.find("Remove these and mark by hand");
    person.double_click(at);
    assert_eq!(left(&person), (vec![LAST[0]], LAST[1]), "by hand, twice");
}

fn click_events(pos: Pos2) -> [Event; 2] {
    [true, false].map(|pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    })
}

fn key_events(key: Key) -> [Event; 2] {
    [true, false].map(|pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    })
}

/// Press, and press again after a few drawings. The computer is busy just then, and hears of
/// it two seconds later. Each press and each letting go gets a drawing of its own.
fn press_and_press_late(person: &mut Person<'_>, press: &[Event; 2], drawings: usize) {
    let queue = |person: &Person<'_>| {
        for event in press {
            person.window.event(event.clone());
        }
    };
    queue(person);
    person.window.step();
    person.window.run_steps(drawings);
    queue(person);
    let time = person.window.ctx.input(|i| i.time);
    person.window.input_mut().time = Some(time + 2.0);
    person.window.step();
    person.window.input_mut().time = None;
    person.look();
}

/// By then the next place has been on show for long enough, but the press was made before
/// anyone can have looked at it.
#[test]
fn a_press_that_waited_while_the_computer_was_busy_settles_nothing() {
    let one_less = (LAST[1..].to_vec(), LAST[1]);
    for drawings in 1..3 {
        for name in ["This is right", "Remove"] {
            let mut person = person_at_the_first_place();
            let at = person.find(name);
            person.window.event(Event::PointerMoved(at));
            press_and_press_late(&mut person, &click_events(at), drawings);
            assert_eq!(left(&person), one_less, "{name}, clicked, {drawings}");
            person.click(name);
            assert_eq!(left(&person).0, LAST[2..], "{name}, after a look");

            let mut person = person_at_the_first_place();
            person.tab_to(name);
            press_and_press_late(&mut person, &key_events(Key::Enter), drawings);
            assert_eq!(left(&person), one_less, "{name}, by keyboard, {drawings}");
        }
        let mut person = person_at_the_first_place();
        person.click("Move");
        let ball = person.on_screen(BALL);
        person.window.event(Event::PointerMoved(ball));
        press_and_press_late(&mut person, &click_events(ball), drawings);
        assert_eq!(left(&person), one_less, "on the video, {drawings}");
    }
}

/// While the clip plays, the next place and its picture come in one drawing, with nothing in
/// between.
#[test]
fn a_place_that_has_just_come_up_while_playing_has_not_been_seen() {
    let mut person = person_at_the_first_place();
    person.tab_to("This is right");
    let session = person.window.state_mut().desk.session_mut().unwrap();
    session.play();
    person.window.step();
    let session = person.window.state_mut().desk.session_mut().unwrap();
    session.pause();
    let at = person.session().frame();
    assert!(LAST[1..].contains(&at), "{at}");
    assert!(person.window.state().is_up_to_date());
    person.window.key_press(Key::Enter);
    person.window.step();
    assert_eq!(left(&person), (LAST.to_vec(), at));
    person.look();
    person.press(Key::Enter);
    assert!(!left(&person).0.contains(&at), "after a look");
}

/// The menu was in front of it, and the click that closes the menu says nothing about it.
#[test]
fn a_place_has_to_be_seen_again_after_a_menu() {
    let mut person = person_at_the_first_place();
    let (right, ball) = (person.find("This is right"), person.on_screen(BALL));
    person.click("Menu");
    let is_open = |p: &Person<'_>| p.window.query_by_label("Keyboard shortcuts").is_some();
    assert!(is_open(&person));
    for at in [ball, right] {
        person.window.event(Event::PointerMoved(at));
        for event in click_events(at) {
            person.window.event(event);
        }
    }
    person.window.step();
    person.look();
    assert!(!is_open(&person));
    assert_eq!(left(&person), (LAST.to_vec(), LAST[0]));
    person.click("This is right");
    assert_eq!(left(&person).0, LAST[1..], "after a look");
}

/// It went down for the place before, though it is let go long after the next one came.
#[test]
fn a_button_held_while_the_next_place_comes_settles_nothing() {
    let mut person = person_at_the_first_place();
    let at = person.find("This is right");
    person.window.event(Event::PointerMoved(at));
    person.look();
    // A press that lasts longer than 0.8 s is no click.
    let step = |person: &mut Person<'_>| {
        let time = person.window.ctx.input(|i| i.time);
        person.window.input_mut().time = Some(time + 0.05);
        person.window.step();
        person.window.input_mut().time = None;
    };
    let ([down, up], [on, off]) = (click_events(at), key_events(Key::ArrowRight));
    for event in [down, on, off] {
        person.window.event(event);
        step(&mut person);
    }
    assert_eq!(left(&person), (LAST.to_vec(), LAST[1]));
    for _ in 0..10 {
        step(&mut person);
    }
    person.window.event(up);
    step(&mut person);
    person.look();
    assert_eq!(left(&person), (LAST.to_vec(), LAST[1]));
    person.click("This is right");
    assert_eq!(left(&person).0, [LAST[0], LAST[2]], "after a look");
}

/// Moving a place says that it is right. The first press of an arrow key shows the last one,
/// and what comes from the same press, or right after it, comes before a look.
#[test]
fn an_arrow_key_moves_a_place_only_after_a_look() {
    let [_, before, last] = LAST;
    for held in [true, false] {
        let mut person = person_at_the_first_place();
        for frame in [last, last + 1] {
            let session = person.window.state_mut().desk.session_mut().unwrap();
            session.show(frame);
            see_picture(&mut person);
        }
        let session = person.window.state_mut().desk.session_mut().unwrap();
        session.use_tool(Some(Tool::Mark));
        let at = |person: &Person<'_>| person.session().object().marks[&last];
        let found = at(&person);
        if held {
            person.hold(Key::ArrowRight);
        } else {
            for _ in 0..2 {
                person.window.key_press(Key::ArrowRight);
                person.window.step();
            }
            person.look();
        }
        assert_eq!(left(&person), (LAST.to_vec(), last), "held: {held}");
        assert_eq!(at(&person), found, "held: {held}");
        person.press(Key::ArrowRight);
        assert_eq!(left(&person).0, [LAST[0], before], "held: {held}");
        assert_ne!(at(&person), found, "held: {held}");
    }
}

/// Nobody can say where the object is in a picture that is not there.
#[test]
fn a_place_without_a_picture_can_only_be_passed() {
    let places = [MISSING, MISSING + 1, MISSING + 2];
    let mut person = person_at_start(LAPTOP, &[Ok(4)]);
    for _ in MISSING..=START {
        person.press(Key::ArrowLeft);
    }
    click_the_ball(&mut person);
    person.click("Next place to check");
    see_picture(&mut person);
    assert_eq!(left(&person), (places.to_vec(), MISSING));
    for name in [
        "This is right",
        "Move",
        "Remove",
        "Remove these and mark by hand",
    ] {
        let button = person.window.get_by_label(name);
        assert!(button.accesskit_node().is_disabled(), "{name}");
    }
    let session = person.window.state_mut().desk.session_mut().unwrap();
    session.use_tool(Some(Tool::Mark));
    person.press(Key::ArrowDown);
    assert_eq!(left(&person), (places.to_vec(), MISSING));
    person.click("Next place to check");
    assert_eq!(left(&person), (places.to_vec(), MISSING + 1));
}

#[test]
fn a_place_can_be_chosen_from_the_list() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_who_lost_it(size);
        if size == LAPTOP_AT_200 {
            person.click("To check (3)");
        }
        assert!(person.window.query_by_label("To check (3)").is_some());
        let time = person.session().clock(LAST[1]);
        person.click(&format!("Place to check at {time}"));
        assert_eq!(person.session().frame(), LAST[1], "at {size}");
    }
}

#[test]
fn the_keyboard_is_enough_to_check_places() {
    let mut person = person_who_lost_it(LAPTOP);
    person.tab_to("Next place to check");
    person.press(Key::Enter);
    see_picture(&mut person);
    person.tab_to("This is right");
    person.press(Key::Enter);
    assert_eq!(left(&person), (LAST[1..].to_vec(), LAST[1]));
    see_picture(&mut person);
    person.tab_to("Remove these and mark by hand");
    person.press(Key::Enter);
    assert_eq!(left(&person), (vec![], LAST[1]));
    assert!(!person.session().object().marks.contains_key(&LAST[2]));
}

/// The other buttons come and go in a short window.
#[test]
fn the_keyboard_stays_on_the_button_for_the_next_place() {
    let mut person = person_who_lost_it(LAPTOP_AT_200);
    assert!(person.window.query_by_label("This is right").is_none());
    person.tab_to("Next place to check");
    for frame in LAST {
        person.press(Key::Enter);
        see_picture(&mut person);
        assert_eq!(person.session().frame(), frame);
    }
    assert!(person.window.query_by_label("This is right").is_some());
}

/// The list is beside the button for the next place until one is chosen. Then others come
/// between them.
#[test]
fn the_keyboard_stays_on_the_place_chosen_in_the_list() {
    let mut person = person_who_lost_it(Vec2::new(1093.0, 614.0));
    assert!(person.window.query_by_label("Remove").is_none());
    person.tab_to("Place to check at");
    for _ in 0..2 {
        person.press(Key::Enter);
        see_picture(&mut person);
        assert_eq!(left(&person), (LAST.to_vec(), LAST[0]));
        person.find("Remove");
        let time = person.session().clock(LAST[0]);
        let name = format!("Place to check at {time}");
        let chosen = person.window.get_by_label(&name);
        assert!(chosen.accesskit_node().is_focused());
    }
}

/// The object in the sample is never lost, but it moves fast.
#[test]
fn a_short_window_keeps_the_room_for_the_graph_until_the_bar_is_wanted() {
    const NEXT: &str = "Next place to check";
    let mut person = Person::at(LAPTOP_AT_200);
    graph_the_sample(&mut person);
    person.click("Parabola");
    assert!(person.sees("Note: This object moved fast for its size, so some places may be wrong."));
    assert!(person.window.query_by_label(NEXT).is_none());
    let height = person.graph_height();
    person.tab_to("Show the places to check");
    person.press(Key::Enter);
    person.click(NEXT);
    assert_eq!(person.session().frame(), 1);
    see_picture(&mut person);
    person.click("This is right");
    assert_eq!(person.session().to_check()[0], 2);
    let frame = person.session().frame();
    person.click("Show the places to check");
    assert_eq!(person.session().frame(), frame);
    assert!(person.window.query_by_label(NEXT).is_none());
    assert_eq!(person.graph_height(), height);

    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    person.find(NEXT);
    assert!(
        person
            .window
            .query_by_label("Show the places to check")
            .is_none()
    );
}

/// Nobody should have to save anything to learn that a result uses them.
#[test]
fn a_result_comes_with_the_warning_and_a_way_to_the_places() {
    let warning = "The curve uses 3 unchecked places.";
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_who_lost_it(size);
        person.click("Finish here");
        assert!(!person.sees(warning), "at {size} there is no curve yet");
        person.click("Straight line");
        assert!(person.sees(warning), "at {size}");
        person.click("Next place to check");
        assert_eq!(person.session().frame(), LAST[0], "at {size}");
        confirm_all(&mut person);
        assert!(!person.sees(warning), "at {size}");
    }
}

/// Hollow triangles in part of the window.
fn signs(person: &Person<'_>, part: Rect) -> usize {
    let is_sign = |shape: &Shape| match shape {
        Shape::Path(path) => {
            let is_hollow = path.closed && path.fill == Color32::TRANSPARENT;
            is_hollow && path.points.len() == 3 && part.contains(path.points[0])
        }
        _ => false,
    };
    shapes(person).iter().filter(|shape| is_sign(shape)).count()
}

/// Where the video is.
fn video(person: &Person<'_>) -> Rect {
    let clip = &person.session().clip;
    let corner = Point::new(clip.width as f64, clip.height as f64);
    Rect::from_two_pos(
        person.on_screen(Point::new(0.0, 0.0)),
        person.on_screen(corner),
    )
}

#[test]
fn places_to_check_have_a_sign_of_their_own_on_the_video_and_the_graph() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_who_lost_it(size);
        let video = video(&person);
        // Each is drawn twice on the video, with a light edge, and once on the graph,
        // which has one more in its key.
        let graph = graph_rect(&person);
        assert_eq!((signs(&person, video), signs(&person, graph)), (6, 4));
        let has_key = |shape: &Shape| match shape {
            Shape::Text(text) => text.galley.text() == "To check (3)" && graph.contains(text.pos),
            _ => false,
        };
        assert!(shapes(&person).iter().any(has_key), "at {size}");
        person.window.get_by_label_contains("4 points, 3 to check");

        confirm_all(&mut person);
        let (video, graph) = (signs(&person, video), signs(&person, graph_rect(&person)));
        assert_eq!((video, graph), (0, 0));
        assert!(person.window.query_by_label_contains("to check").is_none());
    }
}

/// Going to such a place would leave the part, for something that no result uses.
#[test]
fn places_outside_the_part_in_use_are_not_asked_about_until_it_is_wider() {
    let is_asked = |person: &Person<'_>| {
        let next = person.window.query_by_label("Next place to check");
        next.is_some()
    };
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_who_lost_it(size);
        for _ in 0..2 {
            person.click("Next place to check");
        }
        person.click("Start, end and time zero");
        person.click("End here");
        for frame in [LAST[0], LAST[1], LAST[0]] {
            person.click("Next place to check");
            assert_eq!(left(&person), (LAST[..2].to_vec(), frame), "at {size}");
        }
        // The third has the sign of a point that is not used, and not this one as well.
        assert_eq!(signs(&person, video(&person)), 2 * 2, "at {size}");
        see_picture(&mut person);
        confirm_all(&mut person);
        assert!(!is_asked(&person), "at {size}");

        person.click("Start, end and time zero");
        person.click("Use the whole clip");
        assert!(is_asked(&person), "at {size}");
        assert_eq!(left(&person).0, LAST[2..], "at {size}");
        assert_eq!(signs(&person, video(&person)), 2, "at {size}");
    }
}

/// Once the user goes on, it keeps what it has without the bar. Before that the video
/// matters more, and the reason for stopping needs room.
#[test]
fn the_graph_stays_large_enough_above_the_bar() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_who_lost_it(size);
        // As a pixel on the screen of the laptop.
        let height = |person: &Person<'_>| LAPTOP.x / size.x * person.graph_height();
        let stopped = height(&person);
        person.click("Next place to check");
        see_picture(&mut person);
        let stopped = stopped.min(height(&person));
        person.click("Finish here");
        let finished = height(&person);
        person.click("Straight line");
        let curve = height(&person);
        let heights = [stopped, finished, curve];
        assert!(
            stopped >= 150.0 && finished >= 250.0 && curve >= 250.0,
            "{heights:?} at {size}"
        );
    }
}
