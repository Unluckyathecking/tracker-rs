//! A person who says what to track. Nothing is ever tracked but a circle that was on
//! show before.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
#[path = "../person/mod.rs"]
mod person;

mod held;
mod menu;
mod real;
mod seen;
mod several;
mod told;
mod twice;
mod typed;

use eframe::egui::{Event, Key, Modifiers, PointerButton, Pos2, Role, Vec2};
use egui_kittest::kittest::{AccessKitNode, Queryable};
use held::{Held, object};
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tracker_app::model::{Aim, Tool};
use tracker_core::follow::Circle;
use tracker_core::geom::Point;
use tracker_core::track::{Guess, Object};

/// The video while a click waits, as a screen reader tells it.
const LOOKING: &str = "Video. Looking at what you clicked";
const HERE: Point = Point { x: 100.0, y: 100.0 };
/// From the smallest window there can be.
const SIZES: [Vec2; 4] = [
    Vec2::new(480.0, 320.0),
    Vec2::new(546.0, 614.0),
    LAPTOP_AT_200,
    LAPTOP,
];
/// Seconds from one drawing to the next.
const STEP: f32 = 0.05;

/// With the clip open and no length wanted, so that a click means the object.
fn person_at<'a>(size: Vec2) -> (Person<'a>, Held) {
    let held = Held::new();
    let mut person = Person::in_steps(STEP, size, Box::new(held.clone()));
    person.wait("the clip to open", |p| p.shows_video());
    person.click("Skip");
    pass(&mut person, 1.0);
    (person, held)
}

fn pass(person: &mut Person<'_>, seconds: f32) {
    person.window.run_steps((seconds / STEP).round() as usize);
}

fn move_to(person: &mut Person<'_>, at: Pos2) {
    person.window.event(Event::PointerMoved(at));
    person.window.step();
}

/// Rest there until the program has begun to look.
fn rest(person: &mut Person<'_>, at: Point) -> Pos2 {
    let at = person.on_screen(at);
    move_to(person, at);
    pass(person, 0.2);
    at
}

fn button(person: &mut Person<'_>, pos: Pos2, pressed: bool) {
    person.window.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    person.window.step();
    if !pressed {
        // What it asked for has begun.
        person.window.step();
    }
}

/// Down and up at once, as quick as a hand can.
fn quick_click(person: &mut Person<'_>, at: Pos2) {
    button(person, at, true);
    button(person, at, false);
}

/// A finger is nowhere before it comes down, and again once it is lifted.
fn tap(person: &mut Person<'_>, at: Point) {
    let at = person.on_screen(at);
    tap_at(person, at);
}

fn tap_at(person: &mut Person<'_>, at: Pos2) {
    let down = Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    };
    let events = &mut person.window.input_mut().events;
    events.extend([Event::PointerMoved(at), down]);
    person.window.step();
    button(person, at, false);
    person.window.event(Event::PointerGone);
    person.window.step();
}

fn key(person: &mut Person<'_>, key: Key, pressed: bool) {
    person.window.event(Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    // What it asks for begins with the second.
    person.window.run_steps(2);
}

fn aim(person: &Person<'_>) -> Aim {
    person.session().aim()
}

/// Rest on the object, with its circle on show for this long.
fn show_circle(person: &mut Person<'_>, held: &Held, seconds: f32) -> (Pos2, Circle) {
    let at = rest(person, HERE);
    let shown = object(HERE + Point::new(4.0, -3.0), 20.0);
    held.answer(Guess::Clear(shown));
    pass(person, seconds);
    assert_eq!(person.session().found_here(), Some(shown));
    (at, Circle::Found(shown))
}

#[test]
fn a_click_follows_exactly_the_circle_that_was_on_show() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let (mut person, held) = person_at(size);
        let (at, shown) = show_circle(&mut person, &held, 0.6);
        assert!(held.looks()[0].distance(HERE) < 0.01, "at {size}");
        // No hand is quite still.
        quick_click(&mut person, at + Vec2::new(2.0, 1.0));
        assert_eq!(held.followed(), [shown], "at {size}");
        assert_eq!(held.looks().len(), 1);
    }
}

/// Or it would no longer be under the pointer, and a second click in the same place would
/// be on something else.
#[test]
fn the_video_stays_where_it_is_until_the_yes() {
    let (ball, board) = (object(HERE, 15.0), object(HERE, 70.0));
    for size in SIZES {
        for guess in [Guess::Clear(ball), Guess::Unclear(vec![ball, board])] {
            let (mut person, held) = person_at(size);
            let (at, _) = show_circle(&mut person, &held, 1.0);
            assert_eq!(person.on_screen(HERE), at, "on show at {size}");
            let at = at + Vec2::new(12.0, 0.0);
            move_to(&mut person, at);
            quick_click(&mut person, at);
            let place = person.on_screen(HERE);
            assert!(person.sees("Looking at what you clicked."));
            assert_eq!(place, at - Vec2::new(12.0, 0.0), "clicked at {size}");
            held.answer(guess);
            pass(&mut person, 1.0);
            assert_eq!(aim(&person), Aim::Outline);
            assert_eq!(person.on_screen(HERE), place, "asked at {size}");
            person.press(Key::ArrowRight);
            pass(&mut person, 1.0);
            assert_eq!(person.on_screen(HERE), place, "another at {size}");
        }
    }
}

/// Nobody can have seen it.
#[test]
fn a_circle_that_has_only_just_come_is_shown_before_it_is_followed() {
    let (mut person, held) = person_at(LAPTOP);
    let (at, shown) = show_circle(&mut person, &held, 0.35);
    quick_click(&mut person, at);
    assert!(held.followed().is_empty());
    assert_eq!(aim(&person), Aim::Outline);
    pass(&mut person, 0.6);
    quick_click(&mut person, at);
    assert_eq!(held.followed(), [shown]);
    assert_eq!(held.looks().len(), 1, "it was known already");
}

#[test]
fn a_click_before_there_is_a_circle_shows_one_and_begins_nothing() {
    let (mut person, held) = person_at(LAPTOP);
    let at = person.on_screen(HERE);
    move_to(&mut person, at);
    quick_click(&mut person, at);
    pass(&mut person, 1.0);
    assert!(person.sees("Looking at what you clicked."));
    let ball = object(HERE, 20.0);
    held.answer(Guess::Clear(ball));
    pass(&mut person, 1.0);
    assert!(held.followed().is_empty());
    assert!(person.sees("Is this the object?"));
    assert_eq!(person.session().offered(), Some(ball));
    quick_click(&mut person, at);
    assert_eq!(held.followed(), [Circle::Found(ball)]);
}

#[test]
fn a_tap_shows_the_circle_and_the_next_one_follows_it() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let (mut person, held) = person_at(size);
        tap(&mut person, HERE);
        assert_eq!(held.looks().len(), 1, "at {size}");
        let ball = object(HERE + Point::new(2.0, 2.0), 6.0);
        held.answer(Guess::Clear(ball));
        pass(&mut person, 1.0);
        assert!(held.followed().is_empty());
        assert_eq!(person.session().offered(), Some(ball));
        tap(&mut person, HERE);
        assert_eq!(held.followed(), [Circle::Found(ball)], "at {size}");
    }
}

#[test]
fn a_double_click_says_yes_to_nothing() {
    let (mut person, held) = person_at(LAPTOP);
    let at = person.on_screen(HERE);
    move_to(&mut person, at);
    quick_click(&mut person, at);
    let ball = object(HERE, 20.0);
    held.answer(Guess::Clear(ball));
    pass(&mut person, 0.1);
    assert_eq!(aim(&person), Aim::Outline);
    quick_click(&mut person, at);
    pass(&mut person, 1.0);
    assert!(held.followed().is_empty());
    assert_eq!(person.session().offered(), Some(ball));
    quick_click(&mut person, at);
    assert_eq!(held.followed(), [Circle::Found(ball)]);
}

/// The clip has just opened, and the cross is in its middle.
fn enter_in_the_middle(person: &mut Person<'_>, held: &Held, guess: Guess) {
    person.tab_to("Video. ");
    key(person, Key::Enter, true);
    let looks = held.looks();
    assert!(looks[0].distance(Point::new(160.0, 120.0)) < 0.01);
    held.answer(guess);
    pass(person, 0.1);
}

#[test]
fn a_held_key_says_yes_to_nothing() {
    let (mut person, held) = person_at(LAPTOP);
    let ball = object(Point::new(160.0, 120.0), 20.0);
    enter_in_the_middle(&mut person, &held, Guess::Clear(ball));
    for _ in 0..60 {
        key(&mut person, Key::Enter, true);
    }
    assert!(held.followed().is_empty());
    assert_eq!(aim(&person), Aim::Outline);
    key(&mut person, Key::Enter, false);
    key(&mut person, Key::Enter, true);
    assert_eq!(held.followed(), [Circle::Found(ball)]);
}

/// Whoever came with the keyboard is told how to go on with it.
#[test]
fn the_words_fit_the_way_the_question_was_asked() {
    let middle = Point::new(160.0, 120.0);
    let (ball, wall) = (object(middle, 20.0), object(middle, 80.0));
    let one = "If so, press Enter. If not, choose Draw it.";
    let more = "Arrow keys show each, Enter takes it. If none, choose Draw it.";
    for size in SIZES {
        for (all, words) in [(vec![ball], one), (vec![ball, wall], more)] {
            let (mut person, held) = person_at(size);
            enter_in_the_middle(&mut person, &held, Guess::Unclear(all));
            assert!(person.sees(words), "at {size}");
            person.find("Draw it");
            for x in [3.0, 9.0, 15.0] {
                move_to(&mut person, Pos2::new(x, 3.0));
            }
            pass(&mut person, 0.1);
            assert!(!person.sees(words), "at {size}");
            assert!(person.sees("drag from the object's middle to its edge."));
        }
    }
}

/// As it is for somebody with a mouse.
#[test]
fn once_one_of_several_is_chosen_the_keyboard_is_asked_about_that_one() {
    let middle = Point::new(160.0, 120.0);
    let (ball, wall) = (object(middle, 20.0), object(middle, 80.0));
    for size in SIZES {
        let (mut person, held) = person_at(size);
        enter_in_the_middle(&mut person, &held, Guess::Unclear(vec![ball, wall]));
        let place = person.on_screen(middle);
        assert!(person.sees("Which circle is the object?"));
        person.press(Key::ArrowRight);
        assert_eq!(person.session().offered(), Some(wall));
        assert!(!person.sees("Which circle is the object?"), "at {size}");
        assert!(person.sees("Is this the object?"), "at {size}");
        let hint = "If so, press Enter. Arrow keys show another. If none, choose Draw it.";
        assert!(person.sees(hint), "at {size}");
        let asks = |name: String| name.starts_with("Video. Is this the object?");
        let is_video = |node: &AccessKitNode<'_>| node.label().is_some_and(asks);
        assert!(person.window.query_by(is_video).is_some(), "at {size}");
        assert_eq!(person.on_screen(middle), place, "at {size}");
    }
}

/// A box gives up the keyboard with the Enter that ends the typing, and its list closes.
/// Neither that one nor the second of two quick ones is about the circle.
#[test]
fn enter_in_a_text_box_says_yes_to_nothing() {
    let (mut person, held) = person_at(LAPTOP);
    let at = person.on_screen(HERE);
    move_to(&mut person, at);
    quick_click(&mut person, at);
    let ball = object(HERE, 20.0);
    held.answer(Guess::Clear(ball));
    pass(&mut person, 0.6);
    person.tab_to("Slow motion?");
    person.press(Key::Space);
    person.tab_to("Other");
    person.type_text("240");
    for press in 1..=2 {
        person.press(Key::Enter);
        assert_eq!(person.session().project().filmed_at, Some(240.0));
        assert!(held.followed().is_empty(), "press {press}");
        assert_eq!(aim(&person), Aim::Outline);
    }
    pass(&mut person, 0.6);
    assert!(held.followed().is_empty());
    // By now it can only be about the circle.
    person.press(Key::Enter);
    assert_eq!(held.followed(), [Circle::Found(ball)]);
}

/// Its middle is far from the cross, which need not be moved there.
#[test]
fn the_keyboard_says_yes_to_a_circle_that_is_far_off() {
    let (mut person, held) = person_at(LAPTOP);
    let far = object(Point::new(60.0, 60.0), 20.0);
    enter_in_the_middle(&mut person, &held, Guess::Far(far));
    key(&mut person, Key::Enter, false);
    pass(&mut person, 0.6);
    // On something else, it asks about that.
    person.press(Key::ArrowRight);
    person.press(Key::Enter);
    assert!(held.followed().is_empty());
    assert_eq!(held.looks().len(), 2);
    held.answer(Guess::Far(far));
    pass(&mut person, 0.6);
    person.press(Key::Enter);
    assert_eq!(held.followed(), [Circle::Found(far)]);
}

/// Whoever clicked can answer with the keyboard. It means the place that was clicked, or
/// Enter would ask about another.
#[test]
fn enter_on_the_video_answers_what_was_asked_with_the_mouse() {
    let ball = object(HERE, 20.0);
    for guess in [Guess::Unclear(vec![ball]), Guess::Far(ball)] {
        let (mut person, held) = person_at(LAPTOP);
        let at = person.on_screen(HERE);
        move_to(&mut person, at);
        quick_click(&mut person, at);
        held.answer(guess);
        pass(&mut person, 0.6);
        person.tab_to("Video. ");
        assert!(person.sees("If so, press Enter. If not, choose Draw it."));
        person.press(Key::Enter);
        assert_eq!(held.followed(), [Circle::Found(ball)]);
        assert_eq!(held.looks().len(), 1);
    }
}

/// The likeliest is on show already. But the board holds each click on the ball as well, so
/// the first one only asks about the ball. Enter is pressed out of habit, so there it has to
/// be chosen first.
#[test]
fn the_likeliest_of_several_takes_a_yes_of_its_own() {
    let (ball, board) = (
        object(HERE, 15.0),
        object(HERE + Point::new(30.0, 0.0), 70.0),
    );
    let guess = || Guess::Unclear(vec![ball, board]);

    let (mut person, held) = person_at(LAPTOP);
    let at = person.on_screen(HERE);
    move_to(&mut person, at);
    quick_click(&mut person, at);
    held.answer(guess());
    pass(&mut person, 0.6);
    assert!(person.sees("Which circle is the object?"));
    for name in ["Draw it", "Mark by hand", "Next circle"] {
        person.find(name);
    }
    // Anywhere in it, and nothing new is looked for.
    let edge = person.on_screen(HERE + Point::new(-12.0, 0.0));
    move_to(&mut person, edge);
    quick_click(&mut person, edge);
    pass(&mut person, 0.6);
    assert!(held.followed().is_empty());
    quick_click(&mut person, edge);
    assert_eq!(held.followed(), [Circle::Found(ball)]);
    assert_eq!(held.looks().len(), 1);

    let (mut person, held) = person_at(LAPTOP);
    tap(&mut person, HERE);
    held.answer(guess());
    pass(&mut person, 0.6);
    tap(&mut person, HERE + Point::new(10.0, 0.0));
    pass(&mut person, 0.6);
    assert!(held.followed().is_empty());
    tap(&mut person, HERE + Point::new(10.0, 0.0));
    assert_eq!(held.followed(), [Circle::Found(ball)]);
    assert_eq!(held.looks().len(), 1);

    let (mut person, held) = person_at(LAPTOP);
    enter_in_the_middle(&mut person, &held, guess());
    key(&mut person, Key::Enter, false);
    pass(&mut person, 0.6);
    for _ in 0..2 {
        person.press(Key::Enter);
        pass(&mut person, 0.6);
        assert!(held.followed().is_empty());
        assert_eq!(person.session().offered(), Some(ball));
    }
    let name = "Video. Which circle is the object? Choose with the arrow keys, then Enter tracks it. If it is none of them, the button Draw it lets you draw one";
    assert!(person.window.query_by_label(name).is_some());
    // To the other and back, and the cross stays where it was.
    person.press(Key::ArrowRight);
    assert_eq!(person.session().offered(), Some(board));
    person.press(Key::ArrowLeft);
    pass(&mut person, 0.6);
    person.press(Key::Enter);
    assert_eq!(held.followed(), [Circle::Found(ball)]);
}

#[test]
fn another_circle_is_one_click_or_key_away() {
    let (ball, board) = (
        object(HERE, 15.0),
        object(HERE + Point::new(30.0, 0.0), 70.0),
    );
    let ways: [fn(&mut Person<'_>); 3] = [
        |person| person.click("Next circle"),
        |person| person.press(Key::ArrowRight),
        |person| person.press(Key::ArrowUp),
    ];
    for way in ways {
        let (mut person, held) = person_at(LAPTOP);
        let at = person.on_screen(HERE);
        move_to(&mut person, at);
        quick_click(&mut person, at);
        held.answer(Guess::Unclear(vec![board, ball]));
        pass(&mut person, 0.6);
        assert_eq!(person.session().offered(), Some(board));
        way(&mut person);
        assert_eq!(person.session().offered(), Some(ball));
        assert_eq!(person.session().frame(), 0);
        // Nobody can have seen it yet.
        move_to(&mut person, at);
        quick_click(&mut person, at);
        assert!(held.followed().is_empty());
        pass(&mut person, 0.6);
        quick_click(&mut person, at);
        assert_eq!(held.followed(), [Circle::Found(ball)]);
    }
}

#[test]
fn a_slow_look_holds_nothing_up_and_comes_to_nothing_elsewhere() {
    let (mut person, held) = person_at(LAPTOP);
    rest(&mut person, HERE);
    // The window goes on, and only one look is under way however often the pointer rests.
    for x in 1..10 {
        rest(&mut person, HERE + Point::new(15.0 * f64::from(x), 0.0));
        assert_eq!(held.looks().len(), 1);
    }
    held.answer(Guess::Clear(object(HERE, 20.0)));
    pass(&mut person, 0.4);
    assert_eq!(person.session().found_here(), None);
    let looks = held.looks();
    assert_eq!(looks.len(), 2);
    assert!(looks[1].distance(HERE + Point::new(135.0, 0.0)) < 0.01);

    // Nor does one come to anything in another frame.
    person.press(Key::ArrowRight);
    assert_eq!(person.session().frame(), 1);
    held.answer(Guess::Clear(object(looks[1], 20.0)));
    pass(&mut person, 0.1);
    assert_eq!(person.session().found_here(), None);
    assert!(held.followed().is_empty());
}

/// On a slow computer a look takes long enough to press something again.
#[test]
fn nothing_is_tracked_while_a_slow_look_goes_on() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let (mut person, held) = person_at(size);
        let at = person.on_screen(HERE);
        move_to(&mut person, at);
        quick_click(&mut person, at);
        held.answer(Guess::Clear(object(HERE, 15.0)));
        pass(&mut person, 1.0);
        assert_eq!(aim(&person), Aim::Outline);

        // Something else, and then more of the same while nothing comes of it.
        let place = HERE + Point::new(100.0, 0.0);
        let there = person.on_screen(place);
        move_to(&mut person, there);
        quick_click(&mut person, there);
        for _ in 0..3 {
            assert!(person.sees("Looking at what you clicked."), "at {size}");
            assert!(person.window.query_by_label(LOOKING).is_some());
            assert_eq!(person.session().offered(), None);
            pass(&mut person, 1.0);
            quick_click(&mut person, there);
            person.press(Key::Enter);
            // Where the circle before was.
            quick_click(&mut person, at);
            quick_click(&mut person, there);
        }
        assert!(held.followed().is_empty(), "at {size}");
        // One at a time, and none of those in between is ever done.
        assert_eq!(held.looks().len(), 2);
        held.answer(Guess::Clear(object(HERE, 15.0)));
        pass(&mut person, 0.2);
        assert_eq!(person.session().offered(), None);
        assert_eq!(held.looks().len(), 3);
        let ball = object(place, 10.0);
        held.answer(Guess::Clear(ball));
        pass(&mut person, 1.0);
        assert_eq!(person.session().offered(), Some(ball));
        assert!(held.followed().is_empty());
        quick_click(&mut person, there);
        assert_eq!(held.followed(), [Circle::Found(ball)]);
    }
}

#[test]
fn a_circle_goes_when_the_pointer_leaves_it() {
    let (mut person, held) = person_at(LAPTOP);
    let (at, _) = show_circle(&mut person, &held, 0.6);
    let elsewhere = at + Vec2::new(40.0, 0.0);
    move_to(&mut person, elsewhere);
    assert_eq!(person.session().found_here(), None);
    quick_click(&mut person, elsewhere);
    pass(&mut person, 0.6);
    assert!(held.followed().is_empty());
}

/// A pointer at rest sends nothing, so the window has to wake itself.
#[test]
fn a_look_that_is_wanted_begins_by_itself() {
    let (mut person, held) = person_at(LAPTOP);
    let at = person.on_screen(HERE);
    move_to(&mut person, at);
    let mut passes = 0;
    while !person.session().wants_look() {
        person.window.step();
        passes += 1;
        assert!(passes < 10);
    }
    let output = &person.window.output().viewport_output;
    let delay = output.values().map(|viewport| viewport.repaint_delay).min();
    assert_eq!(delay, Some(std::time::Duration::ZERO));
    person.window.step();
    assert_eq!(held.looks().len(), 1);
}

#[test]
fn a_circle_of_one_frame_is_never_followed_in_another() {
    let (mut person, held) = person_at(LAPTOP);
    let (at, _) = show_circle(&mut person, &held, 0.6);
    button(&mut person, at, true);
    person.press(Key::ArrowRight);
    assert_eq!(person.session().frame(), 1);
    button(&mut person, at, false);
    pass(&mut person, 0.4);
    assert!(held.followed().is_empty());

    // Nor is a drag that began in one.
    button(&mut person, at, true);
    for far in [10.0, 20.0, 30.0] {
        move_to(&mut person, at + Vec2::new(far, 0.0));
        pass(&mut person, 0.1);
    }
    assert!(person.session().is_drawing());
    person.press(Key::ArrowRight);
    assert!(!person.session().is_drawing());
    button(&mut person, at + Vec2::new(30.0, 0.0), false);
    assert!(held.followed().is_empty());
}

fn drag(person: &mut Person<'_>, from: Pos2, to: Pos2) {
    move_to(person, from);
    button(person, from, true);
    for part in [0.25, 0.5, 0.75, 1.0] {
        move_to(person, from.lerp(to, part));
        pass(person, 0.05);
    }
    button(person, to, false);
}

/// So many points on the screen, in pixels of the video.
fn in_pixels(person: &Person<'_>, points: f64) -> f64 {
    let pixel = person.on_screen(Point::new(1.0, 0.0)).x - person.on_screen(Point::default()).x;
    points / f64::from(pixel)
}

fn assert_drawn(held: &Held, middle: Point, by: f64) {
    let followed = held.followed();
    let [Circle::Drawn { centre, radius }] = followed[..] else {
        panic!("{followed:?}");
    };
    assert!(centre.distance(middle) < 0.01, "{centre:?}");
    assert!((radius - by).abs() < 0.01, "{radius}");
}

/// Whether the program is sure, asks, or has found nothing.
#[test]
fn the_same_drag_always_draws_the_circle() {
    let ball = object(HERE, 40.0);
    let both = vec![ball, object(HERE, 10.0)];
    let answers = [
        None,
        Some(Guess::Clear(ball)),
        Some(Guess::Far(ball)),
        Some(Guess::Unclear(both)),
        Some(Guess::Nothing),
    ];
    for size in [LAPTOP_AT_200, LAPTOP] {
        for is_click in [false, true] {
            for answer in &answers {
                let (mut person, held) = person_at(size);
                let at = rest(&mut person, HERE);
                if is_click {
                    quick_click(&mut person, at);
                }
                if let Some(guess) = answer {
                    held.answer(guess.clone());
                }
                pass(&mut person, 0.6);
                let to = person.on_screen(HERE + Point::new(0.0, 25.0));
                drag(&mut person, at, to);
                println!("{answer:?} at {size}, clicked: {is_click}");
                assert_drawn(&held, HERE, 25.0);
            }
        }
    }
}

/// The usual mistake: the circle on show is round something much larger behind the ball.
/// A drag that begins inside it never says yes to it.
#[test]
fn a_drag_inside_a_much_larger_wrong_circle_draws_and_says_yes_to_nothing() {
    let wall = object(HERE + Point::new(25.0, 20.0), 90.0);
    let behind = object(HERE + Point::new(10.0, 0.0), 60.0);
    for size in SIZES {
        for guess in [
            Guess::Unclear(vec![wall]),
            Guess::Unclear(vec![wall, behind]),
        ] {
            let (mut person, held) = person_at(size);
            let at = person.on_screen(HERE);
            move_to(&mut person, at);
            quick_click(&mut person, at);
            held.answer(guess);
            pass(&mut person, 0.6);
            assert_eq!(person.session().offered(), Some(wall), "at {size}");

            button(&mut person, at, true);
            pass(&mut person, 0.3);
            assert!(held.followed().is_empty(), "pressed at {size}");
            let to = person.on_screen(HERE + Point::new(0.0, 20.0));
            for part in [0.25, 0.5, 0.75, 1.0] {
                move_to(&mut person, at.lerp(to, part));
                assert!(held.followed().is_empty(), "drawing at {size}");
            }
            let (middle, radius) = person.session().circle().unwrap();
            assert!(middle.distance(HERE) < 0.01 && (radius - 20.0).abs() < 0.01);
            button(&mut person, to, false);
            assert_drawn(&held, HERE, 20.0);
        }
    }
}

/// It may be a circle round a small ball, and says yes to no other.
#[test]
fn a_very_short_drag_is_not_a_yes() {
    for is_click in [false, true] {
        let (mut person, held) = person_at(LAPTOP);
        let at = rest(&mut person, HERE);
        if is_click {
            quick_click(&mut person, at);
        }
        held.answer(Guess::Clear(object(HERE, 30.0)));
        pass(&mut person, 0.6);
        let to = at + Vec2::new(4.0, 0.0);
        drag(&mut person, at, to);
        assert!(held.followed().is_empty());
        assert_eq!(aim(&person), Aim::Circle);
        // Now that a circle is asked for, the same drag is enough.
        pass(&mut person, 0.6);
        drag(&mut person, at, to);
        assert_drawn(&held, HERE, in_pixels(&person, 4.0));
    }
}

#[test]
fn a_circle_is_drawn_with_two_clicks_or_the_keyboard() {
    let (mut person, held) = person_at(LAPTOP);
    let at = person.on_screen(HERE);
    move_to(&mut person, at);
    quick_click(&mut person, at);
    held.answer(Guess::Nothing);
    pass(&mut person, 0.6);
    assert!(person.sees("No clear edge found here."));
    quick_click(&mut person, at);
    assert!(person.sees("Click the edge of the object."));
    // The second half of a double click is no edge.
    quick_click(&mut person, at);
    assert!(held.followed().is_empty());
    pass(&mut person, 0.6);
    let edge = person.on_screen(HERE + Point::new(25.0, 0.0));
    move_to(&mut person, edge);
    quick_click(&mut person, edge);
    assert_drawn(&held, HERE, 25.0);

    let (mut person, held) = person_at(LAPTOP);
    enter_in_the_middle(&mut person, &held, Guess::Nothing);
    key(&mut person, Key::Enter, false);
    pass(&mut person, 0.6);
    person.press(Key::Enter);
    pass(&mut person, 0.6);
    person.press_with(Modifiers::SHIFT, Key::ArrowDown);
    person.press(Key::Enter);
    assert_drawn(&held, Point::new(160.0, 120.0), 10.0);
}

#[test]
fn the_middle_of_a_circle_does_not_begin_a_line() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let (mut person, held) = person_at(size);
        let at = person.on_screen(HERE);
        move_to(&mut person, at);
        quick_click(&mut person, at);
        held.answer(Guess::Nothing);
        pass(&mut person, 0.6);
        let at = person.on_screen(HERE);
        move_to(&mut person, at);
        quick_click(&mut person, at);
        assert_eq!(aim(&person), Aim::Circle);
        assert!(person.session().is_drawing(), "at {size}");

        person.click("Step: Length");
        assert_eq!(aim(&person), Aim::Length);
        let ends = [Point::new(150.0, 60.0), Point::new(150.0, 160.0)];
        let on_screen = ends.map(|end| person.on_screen(end));
        move_to(&mut person, on_screen[0]);
        pass(&mut person, 0.2);
        assert_eq!(person.session().line(), None, "at {size}");
        quick_click(&mut person, on_screen[0]);
        // The words may have changed the room for the picture.
        let last = person.on_screen(ends[1]);
        move_to(&mut person, last);
        quick_click(&mut person, last);
        let (a, b) = person.session().line().expect("a line was drawn");
        assert!(a.distance(ends[0]) < 0.01, "{a:?} at {size}");
        assert!(b.distance(ends[1]) < 0.01, "{b:?} at {size}");
    }
}

/// A place put by hand is where the user clicks, and nothing is looked for.
#[test]
fn marking_by_hand_shows_no_circle() {
    let (mut person, held) = person_at(LAPTOP);
    person.click("Mark by hand");
    assert_eq!(aim(&person), Aim::Object(Tool::Mark));
    let at = rest(&mut person, HERE);
    pass(&mut person, 1.0);
    quick_click(&mut person, at);
    assert!(held.looks().is_empty() && held.followed().is_empty());
    let mark = person.session().object().marks[&0];
    assert!(mark.pixel.distance(HERE) < 0.01 && mark.run.is_none());
}
