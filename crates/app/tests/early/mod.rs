//! What is done before a picture has reached the screen must not count for it.

mod by_key;
mod late;
mod order;
mod reading;
mod tool;

use crate::gap::Gap;
use crate::person::{LAPTOP, LAPTOP_AT_200, Person};
use eframe::egui::{Event, Key, Modifiers, Painter, PointerButton, Pos2, Role, pos2};
use egui_kittest::kittest::Queryable;
use std::cell::RefCell;
use std::num::NonZeroUsize;
use std::thread::sleep;
use std::time::Duration;
use tracker_core::geom::Point;
use tracker_core::project::ClipRange;

type Done = Box<dyn Fn() + Send + Sync>;

thread_local! {
    /// What waits to be drawn, by graphics that take as long as the test likes.
    static WAITING: RefCell<Vec<Done>> = RefCell::default();
}

fn slowly(_: &Painter, done: Done) {
    WAITING.with_borrow_mut(|waiting| waiting.push(done));
}

/// Let everything sent so far reach the screen.
fn draw(person: &mut Person<'_>) {
    for done in WAITING.take() {
        done();
    }
    person.look();
    sleep(Duration::from_millis(60));
    person.look();
}

const HERE: Point = Point { x: 20.0, y: 20.0 };
const THERE: Point = Point { x: 40.0, y: 30.0 };

/// Ready to draw the line.
fn opened(is_slow: bool) -> Person<'static> {
    let mut person = Person::with(LAPTOP, Box::new(Gap::new()));
    if is_slow {
        person.window.state_mut().watch(slowly);
    }
    person.wait("the clip to open", |p| p.shows_video());
    person
}

/// Ready to mark by hand, with the first picture on the screen.
fn marking() -> Person<'static> {
    marking_with(true)
}

fn marking_with(is_slow: bool) -> Person<'static> {
    let mut person = opened(is_slow);
    person.click("Skip");
    person.click("Mark by hand");
    draw(&mut person);
    person
}

fn click(person: &mut Person<'_>, at: Point) {
    let at = person.on_screen(at);
    person.click_at(at);
}

fn marked(person: &Person<'_>) -> Vec<usize> {
    person.session().object().marks.keys().copied().collect()
}

fn says(person: &Person<'_>, words: &str) -> bool {
    let found = person
        .window
        .query_by(|node| node.role() == Role::Label && node.value().unwrap_or_default() == words);
    found.is_some()
}

#[test]
fn a_quick_second_click_is_not_saved_for_a_picture_nobody_could_see() {
    let mut person = marking();
    click(&mut person, HERE);
    assert_eq!(marked(&person), [0]);
    // The next picture has been sent, but the screen still shows the first.
    assert_eq!(person.session().frame(), 1);
    click(&mut person, THERE);
    assert_eq!(marked(&person), [0]);
    let first = person.session().object().marks[&0].pixel;
    assert!(first.distance(HERE) < 1.0, "{first:?}");
    assert!(says(&person, "The next picture is still arriving."));

    draw(&mut person);
    assert!(says(&person, "Now do that again."));
    click(&mut person, THERE);
    assert_eq!(marked(&person), [0, 1]);
    assert!(!says(&person, "The next picture is still arriving."));
}

/// A press waits in the queue while the window is busy drawing. By the time it is
/// heard, the program has moved on.
#[test]
fn a_press_on_the_old_picture_does_not_count_when_let_go_on_the_new_one() {
    let mut person = marking();
    click(&mut person, HERE);
    let at = person.on_screen(THERE);
    at_once(&mut person, vec![Event::PointerMoved(at), button(at, true)]);
    draw(&mut person);
    at_once(&mut person, vec![button(at, false)]);
    person.look();
    assert_eq!(marked(&person), [0]);
    assert!(says(&person, "Now do that again."));
}

/// A slow computer hears of all of this in one go. Where the pointer went afterwards
/// is not where the click was.
#[test]
fn clicks_heard_of_all_at_once_are_told_apart() {
    let mut person = marking();
    let (here, there) = (person.on_screen(HERE), person.on_screen(THERE));
    at_once(&mut person, [clicking(here), clicking(there)].concat());
    person.look();
    assert_eq!(marked(&person), [0]);
    let first = person.session().object().marks[&0].pixel;
    assert!(first.distance(HERE) < 1.0, "{first:?}");
    assert!(says(&person, "The next picture is still arriving."));
}

/// The first mark makes room for the graph, so the picture moves. Until that can be
/// seen, a click where the picture was is still a click on it.
#[test]
fn a_click_where_the_picture_was_is_not_lost_without_a_word() {
    let mut person = marking();
    let corner = Point::new(1.0, 1.0);
    let at = person.on_screen(corner);
    click(&mut person, HERE);
    assert!(at.distance(person.on_screen(corner)) > 20.0);
    person.click_at(at);
    assert_eq!(marked(&person), [0]);
    assert!(says(&person, "The next picture is still arriving."));
}

#[test]
fn keys_do_not_change_a_mark_that_cannot_be_seen_yet() {
    let mut person = marking();
    click(&mut person, HERE);
    person.press(Key::ArrowRight);
    let before = person.session().object().marks[&0].pixel;
    assert!(before.distance(HERE) < 0.5, "{before:?}");
    draw(&mut person);
    person.press(Key::ArrowRight);
    let after = person.session().object().marks[&0].pixel;
    assert!((after - before).distance(Point::new(1.0, 0.0)) < 1e-6);

    person.click("Done");
    person.press(Key::PageDown);
    draw(&mut person);
    person.press(Key::PageUp);
    person.press(Key::Delete);
    assert_eq!(marked(&person), [0]);
    draw(&mut person);
    person.press(Key::Delete);
    assert!(marked(&person).is_empty());
}

#[test]
fn the_line_is_drawn_on_a_picture_that_can_be_seen() {
    let mut person = opened(true);
    person.drag_on_video(HERE, THERE);
    assert!(person.session().line().is_none());
    assert!(says(&person, "The next picture is still arriving."));
    draw(&mut person);
    person.drag_on_video(HERE, THERE);
    let (a, b) = person.session().line().expect("a line");
    assert!(a.distance(HERE) < 1.0 && b.distance(THERE) < 1.0);
}

#[test]
fn a_click_while_playing_stops_and_asks_for_another() {
    let mut person = marking();
    click(&mut person, HERE);
    draw(&mut person);
    let there = person.on_screen(THERE);
    at_once(&mut person, vec![key(Key::Space)]);
    assert!(person.session().is_playing());
    at_once(&mut person, clicking(there));
    assert!(!person.session().is_playing());
    assert_eq!(marked(&person), [0]);
    let frame = person.session().frame();
    assert!(frame > 1);
    draw(&mut person);
    click(&mut person, THERE);
    assert_eq!(marked(&person), [0, frame]);
}

type Change = fn(&mut Person<'_>);

/// What can happen on the screen while the button is down, on fast graphics and slow.
const MEANWHILE: [(bool, Change); 4] = [
    (false, show_another_frame),
    (true, show_another_frame),
    (false, move_the_picture),
    (true, move_the_picture),
];

fn show_another_frame(person: &mut Person<'_>) {
    let frame = person.session().frame();
    let (key, next) = if frame == 0 {
        (Key::PageDown, 1)
    } else {
        (Key::PageUp, frame - 1)
    };
    person.press(key);
    draw(person);
    assert_eq!(person.session().frame(), next);
}

fn move_the_picture(person: &mut Person<'_>) {
    let before = person.on_screen(HERE);
    person.window.set_size(LAPTOP * 0.8);
    draw(person);
    assert!(before.distance(person.on_screen(HERE)) > 5.0);
}

fn move_to(person: &mut Person<'_>, at: Pos2) {
    at_once(person, vec![Event::PointerMoved(at)]);
}

/// Take hold here and move a little, which counts so far.
fn take_hold(person: &mut Person<'_>, from: Pos2, to: Pos2) {
    move_to(person, from);
    at_once(person, vec![button(from, true)]);
    move_to(person, from.lerp(to, 0.4));
    move_to(person, from.lerp(to, 0.5));
}

fn let_go(person: &mut Person<'_>, at: Pos2) {
    move_to(person, at);
    at_once(person, vec![button(at, false)]);
    draw(person);
    assert!(says(person, "Now do that again."));
}

#[test]
fn a_click_is_for_one_picture_in_one_place_or_for_none() {
    for (is_slow, change) in MEANWHILE {
        let mut person = marking_with(is_slow);
        let at = person.on_screen(HERE);
        move_to(&mut person, at);
        at_once(&mut person, vec![button(at, true)]);
        change(&mut person);
        let_go(&mut person, at);
        assert!(marked(&person).is_empty());
        let frame = person.session().frame();
        click(&mut person, THERE);
        assert_eq!(marked(&person), [frame]);
    }
}

#[test]
fn a_line_is_for_one_picture_in_one_place_or_there_is_none() {
    for (is_slow, change) in MEANWHILE {
        let mut person = opened(is_slow);
        draw(&mut person);
        let (from, to) = (person.on_screen(HERE), person.on_screen(THERE));
        take_hold(&mut person, from, to);
        assert!(person.session().line().is_some());
        change(&mut person);
        let_go(&mut person, to);
        assert!(person.session().line().is_none());
        person.drag_on_video(HERE, THERE);
        assert!(person.session().line().is_some());
    }
}

#[test]
fn the_end_of_a_line_goes_back_if_the_picture_moves_under_it() {
    for is_slow in [false, true] {
        let mut person = opened(is_slow);
        draw(&mut person);
        person.drag_on_video(HERE, THERE);
        draw(&mut person);
        let line = person.session().line();
        let (from, to) = (person.on_screen(THERE), person.on_screen(HERE));
        take_hold(&mut person, from, to);
        assert_ne!(person.session().line(), line);
        move_the_picture(&mut person);
        let_go(&mut person, to);
        assert_eq!(person.session().line(), line);
    }
}

#[test]
fn the_zero_goes_back_if_the_picture_changes_under_it() {
    for (is_slow, change) in MEANWHILE {
        let mut person = marking_with(is_slow);
        click(&mut person, HERE);
        draw(&mut person);
        person.click("Done");
        draw(&mut person);
        let zero = |person: &Person<'_>| person.session().project().zero().place;
        let before = zero(&person);
        let from = person.on_screen(before);
        let to = person.on_screen(THERE);
        take_hold(&mut person, from, to);
        assert!(zero(&person).distance(before) > 1.0);
        change(&mut person);
        let_go(&mut person, to);
        assert_eq!(zero(&person), before);
        // The mark made before that is not undone with it.
        assert_eq!(marked(&person), [0]);
    }
}

#[test]
fn a_refusal_is_said_along_with_a_problem() {
    let mut person = marking();
    let problem = "The disk is full.";
    person.window.state_mut().desk.problem = Some(problem.into());
    draw(&mut person);
    click(&mut person, HERE);
    click(&mut person, THERE);
    assert_eq!(marked(&person), [0]);
    assert!(says(&person, problem));
    assert!(says(
        &person,
        "The next picture is still arriving. \
         What you did came too early, so it was not used. Wait a moment."
    ));
}

/// On a small screen both are said in the same place.
#[test]
fn a_refusal_comes_before_a_warning_about_the_results() {
    let mut person = Person::with(LAPTOP_AT_200, Box::new(Gap::new()));
    person.window.state_mut().watch(slowly);
    person.wait("the clip to open", |p| p.shows_video());
    person.click("Skip");
    person.click("Mark by hand");
    for at in [HERE, THERE] {
        draw(&mut person);
        click(&mut person, at);
    }
    draw(&mut person);
    person.click("Done");
    draw(&mut person);
    assert!(!person.session().remarks().is_empty());
    person.press(Key::PageUp);
    let from = person.on_screen(person.session().project().zero().place);
    let to = person.on_screen(THERE);
    take_hold(&mut person, from, to);
    let_go(&mut person, to);
    assert!(person.session().project().zero().place.distance(HERE) < 1.0);
}

/// Another repaint in the meantime, such as for the pointer, takes away the one asked
/// for when the picture was drawn.
#[test]
fn the_window_looks_again_as_soon_as_the_picture_must_have_come() {
    let mut person = marking();
    click(&mut person, HERE);
    for done in WAITING.take() {
        done();
    }
    move_to(&mut person, pos2(3.0, 3.0));
    move_to(&mut person, pos2(4.0, 3.0));
    let next = person.window.output().viewport_output.values().next();
    if next.expect("a window").repaint_delay > Duration::from_millis(50) {
        // Then it must have come already.
        person.window.step();
        assert!(person.window.state().is_up_to_date());
    }
}

/// How many clicks the window says were not used.
fn lost(person: &Person<'_>) -> usize {
    let many = (2..20).find(|n| says(person, &format!("{n} clicks or keys were not used.")));
    let one = [
        "The last time was before this picture came, so it was not used.",
        "What you did came too early, so it was not used. Wait a moment.",
        "Something else came at the same moment. Check what you have so far.",
        "It moved while the button was down, so no point was put.",
        "So no point was put. Go on to the next frame.",
        "One click or key was not used. Check what you have so far.",
    ];
    many.unwrap_or(usize::from(one.iter().any(|hint| says(person, hint))))
}

/// A click that is not used is a point missing from the graph, so the person has to
/// know, however many come while the window is busy. One frame here has no picture.
#[test]
fn every_click_is_used_or_said_to_be_lost() {
    for is_slow in [false, true] {
        for bursts in [[1, 1], [1, 3], [3, 1], [2, 5]] {
            for is_together in [false, true] {
                for by_key in [false, true] {
                    count_clicks(is_slow, bursts, is_together, by_key);
                }
            }
        }
    }
}

fn count_clicks(is_slow: bool, bursts: [usize; 2], is_together: bool, by_key: bool) {
    let case = format!("slow {is_slow}, {bursts:?}, together {is_together}, keys {by_key}");
    let mut person = marking_with(is_slow);
    // This makes room for the graph, and from then on the picture stays where it is.
    click(&mut person, THERE);
    if by_key {
        person.tab_to("Video. ");
    }
    draw(&mut person);
    let mut all = 1;
    for clicks in bursts {
        let one = if by_key {
            vec![key(Key::Enter)]
        } else {
            clicking(person.on_screen(THERE))
        };
        let events = vec![one; clicks].concat();
        let at_a_time = if is_together { events.len() } else { 1 };
        for some in events.chunks(at_a_time) {
            at_once(&mut person, some.to_vec());
        }
        person.look();
        all += clicks;
        let used = marked(&person).len();
        assert!(used > 1, "{case}");
        assert_eq!(used + lost(&person), all, "{case}");
        draw(&mut person);
    }
}

#[test]
fn a_click_in_a_frame_that_is_left_out_is_named() {
    let every_third = ClipRange {
        start: 0,
        end: 9,
        step: NonZeroUsize::new(3).unwrap(),
    };
    let mut person = Person::with(LAPTOP, Box::new(Gap::using(every_third)));
    person.wait("the clip to open", |p| p.shows_video());
    person.click("Skip");
    person.click("Mark by hand");
    click(&mut person, HERE);
    assert_eq!(person.session().frame(), 3);
    person.press(Key::PageDown);
    click(&mut person, THERE);
    assert_eq!(marked(&person), [0]);
    assert_eq!(person.session().frame(), 3);
    assert!(says(&person, "This is the frame to mark."));
    click(&mut person, THERE);
    assert_eq!(marked(&person), [0, 3]);
}

/// The button went down here and was let go there, which is no click. The clicks that
/// come right after it must not hide that.
#[test]
fn a_lost_click_is_named_for_long_enough_to_read_it() {
    for is_slow in [false, true] {
        let mut person = marking_with(is_slow);
        let (here, there) = (person.on_screen(HERE), person.on_screen(THERE));
        let drag = vec![
            Event::PointerMoved(here),
            button(here, true),
            Event::PointerMoved(there),
            button(there, false),
        ];
        at_once(&mut person, drag);
        person.look();
        assert!(marked(&person).is_empty());
        assert!(says(&person, "Click without moving the mouse."));
        for so_far in [vec![0], vec![0, 1]] {
            draw(&mut person);
            click(&mut person, THERE);
            assert_eq!(marked(&person), so_far);
            assert_eq!(lost(&person), 1);
            assert!(says(&person, "Not every click was used."));
        }
        draw(&mut person);
        sleep(Duration::from_secs(2));
        person.press(Key::PageDown);
        draw(&mut person);
        assert_eq!(lost(&person), 0);
    }
}

fn at_once(person: &mut Person<'_>, events: Vec<Event>) {
    person.window.input_mut().events.extend(events);
    person.window.step();
}

fn clicking(at: Pos2) -> Vec<Event> {
    vec![Event::PointerMoved(at), button(at, true), button(at, false)]
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}
