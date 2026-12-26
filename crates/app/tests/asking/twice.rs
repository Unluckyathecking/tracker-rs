//! A yes is a fresh press, made after the circle has been on the screen for a while.
//! Neither the second half of a double click is one, nor what waited while the computer
//! was busy.

use super::*;

/// The computer is busy for so long, and only then sees what was done meanwhile.
fn after_a_stall(person: &mut Person<'_>, seconds: f64) {
    let time = person.window.ctx.input(|i| i.time);
    person.window.input_mut().time = Some(time + seconds);
    person.window.step();
    person.window.input_mut().time = None;
    person.window.step();
}

fn queue_click(person: &mut Person<'_>, pos: Pos2) {
    for pressed in [true, false] {
        person.window.event(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
}

fn queue_enter(person: &mut Person<'_>) {
    for pressed in [true, false] {
        person.window.event(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
    }
}

fn assert_still_open(person: &Person<'_>, held: &Held, when: &str) {
    assert!(held.followed().is_empty(), "{when}");
    assert_eq!(aim(person), Aim::Outline, "{when}");
    assert!(person.session().object().marks.is_empty(), "{when}");
}

/// What the program may say when it is not sure.
fn doubts() -> [Guess; 2] {
    let ball = object(HERE, 15.0);
    [Guess::Unclear(vec![ball]), Guess::Far(ball)]
}

#[test]
fn two_quick_clicks_leave_the_question_open() {
    for guess in doubts() {
        for is_known in [true, false] {
            let (mut person, held) = person_at(LAPTOP);
            let at = rest(&mut person, HERE);
            if is_known {
                held.answer(guess.clone());
                pass(&mut person, 0.6);
            }
            quick_click(&mut person, at);
            quick_click(&mut person, at);
            if !is_known {
                // It takes long, and is clicked again just before it ends.
                pass(&mut person, 3.0);
                quick_click(&mut person, at);
                button(&mut person, at, true);
                held.answer(guess.clone());
                pass(&mut person, 0.1);
                button(&mut person, at, false);
                quick_click(&mut person, at);
            }
            pass(&mut person, 1.0);
            assert_still_open(&person, &held, &format!("known before: {is_known}"));
            quick_click(&mut person, at);
            assert_eq!(held.followed().len(), 1);
        }
    }
}

#[test]
fn two_quick_presses_of_enter_leave_the_question_open() {
    for guess in doubts() {
        for is_slow in [true, false] {
            let (mut person, held) = person_at(LAPTOP);
            person.tab_to("Video. ");
            person.press(Key::Enter);
            if is_slow {
                pass(&mut person, 3.0);
                person.press(Key::Enter);
            }
            held.answer(guess.clone());
            person.window.step();
            queue_enter(&mut person);
            pass(&mut person, 1.0);
            assert_still_open(&person, &held, &format!("slow: {is_slow}"));
            person.press(Key::Enter);
            person.window.step();
            assert_eq!(held.followed().len(), 1);
        }
    }
}

/// The time that has passed since the circle came would be long enough, but nobody saw it
/// for that long before the press.
#[test]
fn what_waited_while_the_computer_was_busy_says_yes_to_nothing() {
    for drawings in 1..5 {
        let when = format!("after {drawings} drawings");
        let (mut person, held) = person_at(LAPTOP);
        let at = person.on_screen(HERE);
        move_to(&mut person, at);
        quick_click(&mut person, at);
        held.answer(Guess::Clear(object(HERE, 15.0)));
        person.window.run_steps(drawings);
        assert_eq!(aim(&person), Aim::Outline, "{when}");
        queue_click(&mut person, at);
        after_a_stall(&mut person, 2.0);
        assert_still_open(&person, &held, &format!("a click {when}"));

        let (mut person, held) = person_at(LAPTOP);
        enter_in_the_middle(&mut person, &held, Guess::Clear(object(HERE, 15.0)));
        key(&mut person, Key::Enter, false);
        person.window.run_steps(drawings);
        queue_enter(&mut person);
        after_a_stall(&mut person, 2.0);
        assert_still_open(&person, &held, &format!("Enter {when}"));
    }
}

/// Under a resting pointer one click is enough, but not one from before the circle came.
#[test]
fn a_click_that_waited_is_not_for_the_circle_that_came_meanwhile() {
    for drawings in 1..5 {
        let (mut person, held) = person_at(LAPTOP);
        let at = rest(&mut person, HERE);
        held.answer(Guess::Clear(object(HERE, 15.0)));
        person.window.run_steps(drawings);
        assert!(person.session().found_here().is_some());
        queue_click(&mut person, at);
        after_a_stall(&mut person, 2.0);
        assert_still_open(&person, &held, &format!("after {drawings} drawings"));
    }
}

/// Nothing else wakes the window while the user waits, and a press would come to nothing.
#[test]
fn the_window_wakes_itself_until_the_circle_counts_as_seen() {
    let (mut person, held) = person_at(LAPTOP);
    tap(&mut person, HERE);
    held.answer(Guess::Clear(object(HERE, 15.0)));
    for _ in 0..8 {
        person.window.step();
        let output = &person.window.output().viewport_output;
        let delay = output.values().map(|viewport| viewport.repaint_delay).min();
        assert!(delay.unwrap().as_secs_f64() <= 0.4, "{delay:?}");
    }
}

/// Quick as a double click, but by a hand that is not still. A long press is no better.
#[test]
fn a_second_click_beside_the_first_is_no_edge_yet() {
    let ways: [fn(&mut Person<'_>, Pos2); 3] = [
        |person, at| {
            move_to(person, at);
            quick_click(person, at);
        },
        |person, at| {
            move_to(person, at);
            button(person, at, true);
            pass(person, 1.0);
            button(person, at, false);
        },
        tap_at,
    ];
    for click in ways {
        let (mut person, held) = person_at(LAPTOP);
        let at = person.on_screen(HERE);
        click(&mut person, at);
        held.answer(Guess::Nothing);
        pass(&mut person, 0.6);

        let beside = at + Vec2::new(4.0, 0.0);
        click(&mut person, at);
        click(&mut person, beside);
        pass(&mut person, 0.6);
        assert!(held.followed().is_empty());
        assert!(person.sees("Click the edge of the object."));
        click(&mut person, beside);
        assert_drawn(&held, HERE, in_pixels(&person, 4.0));
    }
}

/// The circle went with the pointer until then, and now it goes to the cross.
#[test]
fn a_circle_that_the_keyboard_changed_has_to_be_seen_before_enter_takes_it() {
    let (mut person, held) = person_at(LAPTOP);
    let at = person.on_screen(HERE);
    move_to(&mut person, at);
    quick_click(&mut person, at);
    held.answer(Guess::Nothing);
    pass(&mut person, 0.6);
    let middle = at + Vec2::new(30.0, 0.0);
    move_to(&mut person, middle);
    quick_click(&mut person, middle);
    assert!(person.sees("Click the edge of the object."));
    pass(&mut person, 0.6);
    person.tab_to("Video. ");
    let by = in_pixels(&person, 30.0);
    let (_, radius) = person.session().circle().expect("it is being drawn");
    assert!((radius - by).abs() < 0.01, "{radius}");
    person.press(Key::Enter);
    assert!(held.followed().is_empty(), "nobody can have seen it");
    pass(&mut person, 0.6);
    person.press(Key::Enter);
    assert_drawn(&held, HERE + Point::new(by, 0.0), by);
}

/// That click is for the menu, and so is the rest of a double click.
#[test]
fn the_click_that_closes_a_menu_says_yes_to_nothing() {
    for is_asked in [true, false] {
        let (mut person, held) = person_at(LAPTOP);
        let at = rest(&mut person, HERE);
        if is_asked {
            quick_click(&mut person, at);
        }
        held.answer(Guess::Clear(object(HERE, 15.0)));
        pass(&mut person, 0.6);
        let asked = |p: &Person<'_>| (aim(p), p.session().asked_at());
        let before = asked(&person);
        // The pointer stays where it is.
        person.tab_to("Menu");
        person.press(Key::Space);
        pass(&mut person, 0.6);
        let is_open = |p: &Person<'_>| p.window.query_by_label("Keyboard shortcuts").is_some();
        assert!(is_open(&person));
        quick_click(&mut person, at);
        assert!(!is_open(&person));
        quick_click(&mut person, at);
        pass(&mut person, 0.6);
        // Nor does it ask anything new.
        assert_eq!(asked(&person), before, "asked before: {is_asked}");
        assert!(held.followed().is_empty(), "asked before: {is_asked}");
        quick_click(&mut person, at);
        assert_eq!(held.followed().len(), 1);
    }
}

/// Nobody saw it while another frame was on show.
#[test]
fn a_question_that_comes_back_has_to_be_seen_again() {
    let (mut person, held) = person_at(LAPTOP);
    let at = person.on_screen(HERE);
    move_to(&mut person, at);
    quick_click(&mut person, at);
    held.answer(Guess::Clear(object(HERE, 15.0)));
    pass(&mut person, 0.6);
    key(&mut person, Key::ArrowRight, true);
    key(&mut person, Key::ArrowRight, false);
    pass(&mut person, 1.0);
    assert_eq!(
        (person.session().frame(), person.session().offered()),
        (1, None)
    );
    key(&mut person, Key::ArrowLeft, true);
    assert!(person.session().offered().is_some());
    quick_click(&mut person, at);
    pass(&mut person, 0.6);
    assert_still_open(&person, &held, "back again");
    quick_click(&mut person, at);
    assert_eq!(held.followed().len(), 1);
}

/// Whether the next drawing is wanted at once, long after anything was done.
pub fn never_rests(person: &mut Person<'_>) -> bool {
    pass(person, 1.0);
    let output = &person.window.output().viewport_output;
    output
        .values()
        .any(|viewport| viewport.repaint_delay.is_zero())
}

/// Or a core would be busy for as long as the window is open.
#[test]
fn the_window_comes_to_rest_whatever_it_waits_for() {
    let ball = || Guess::Clear(object(HERE, 30.0));
    let mut busy = Vec::new();
    let mut check = |person: &mut Person<'_>, when: &'static str| {
        if never_rests(person) {
            busy.push(when);
        }
    };

    let mut person = Person::in_steps(STEP, LAPTOP, Box::new(Held::new()));
    person.wait("the clip to open", |p| p.shows_video());
    assert_eq!(aim(&person), Aim::Length);
    check(&mut person, "setting the length");
    let at = person.on_screen(HERE);
    quick_click(&mut person, at);
    assert!(person.sees("Click the other end"));
    check(&mut person, "one end of the length");

    let (mut person, held) = person_at(LAPTOP);
    check(&mut person, "the object is wanted");
    let at = rest(&mut person, HERE);
    held.answer(ball());
    check(&mut person, "a circle under the pointer");
    let aside = person.on_screen(HERE + Point::new(0.0, 60.0));
    move_to(&mut person, aside);
    quick_click(&mut person, aside);
    pass(&mut person, 0.2);
    check(&mut person, "looking");
    held.answer(ball());
    pass(&mut person, 0.1);
    assert_eq!(aim(&person), Aim::Outline);
    check(&mut person, "a question");
    move_to(&mut person, at);
    quick_click(&mut person, at);
    assert!(person.session().is_following());
    check(&mut person, "tracking");

    let (mut person, held) = person_at(LAPTOP);
    let at = rest(&mut person, HERE);
    quick_click(&mut person, at);
    held.answer(Guess::Nothing);
    pass(&mut person, 0.1);
    assert_eq!(aim(&person), Aim::Circle);
    check(&mut person, "a circle is wanted");
    quick_click(&mut person, at);
    check(&mut person, "the edge is wanted");

    let (mut person, _) = person_at(LAPTOP);
    person.click("Mark by hand");
    check(&mut person, "marking by hand");
    let at = person.on_screen(HERE);
    quick_click(&mut person, at);
    assert_eq!(person.session().object().marks.len(), 1);
    check(&mut person, "the next frame by hand");
    assert!(busy.is_empty(), "{busy:?}");
}

/// What is hidden or waits behind something else is not counted either.
#[test]
fn the_window_comes_to_rest_with_something_else_to_do() {
    let mut busy = Vec::new();
    let mut check = |person: &mut Person<'_>, when: &'static str| {
        if never_rests(person) {
            busy.push(when);
        }
    };
    for is_asked in [false, true] {
        let (mut person, held) = person_at(LAPTOP);
        let at = rest(&mut person, HERE);
        if is_asked {
            quick_click(&mut person, at);
        }
        held.answer(Guess::Clear(object(HERE, 30.0)));
        pass(&mut person, 0.1);
        person.tab_to("Menu");
        person.press(Key::Space);
        check(&mut person, "a menu");
        person.click("Keyboard shortcuts");
        check(&mut person, "a dialog");
        person.press(Key::Escape);
        person.press_with(Modifiers::COMMAND, Key::T);
        check(&mut person, "the list of tools");
        person.type_text("tape");
        person.press(Key::Enter);
        assert_eq!(person.session().in_hand(), Some("tape"));
        check(&mut person, "a tool in hand");
    }

    let (mut person, held) = person_at(LAPTOP);
    let (at, _) = show_circle(&mut person, &held, 0.6);
    quick_click(&mut person, at);
    held.lose();
    pass(&mut person, 0.2);
    assert!(person.session().was_lost_at_once());
    check(&mut person, "lost at once");
    assert!(busy.is_empty(), "{busy:?}");
}
