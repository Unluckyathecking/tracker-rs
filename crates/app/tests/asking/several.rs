//! A person with two objects, who is asked about one of them.

use super::seen::words_on_show;
use super::*;
use egui_kittest::kittest::AccessKitNode;
use tracker_app::model::Step;

const FRAMES: usize = 10;
/// As long as a name may be before it is cut short.
const NAME: &str = "Trolley with the magnets";

/// Take the pointer off the video, and end the look at wherever it had come to rest on its
/// way. Nothing else is looked at before that.
fn leave(person: &mut Person<'_>, held: &Held) {
    person.window.event(Event::PointerGone);
    person.window.step();
    if !held.looks().is_empty() {
        held.answer(Guess::Nothing);
        person.window.step();
    }
}

/// Click the circle at the same place, and find the object there in this many frames.
fn follow(person: &mut Person<'_>, held: &Held, count: usize) {
    leave(person, held);
    let (at, _) = show_circle(person, held, 0.6);
    quick_click(person, at);
    held.find(count);
    person.wait("tracking to end", |p| p.is_tracked());
}

/// The circle was on show for the object that was chosen then, and is no yes for the other.
#[test]
fn undo_while_the_button_is_down_says_yes_for_no_other_object() {
    let (mut person, held) = person_at(LAPTOP);
    for _ in 0..3 {
        person.press(Key::ArrowRight);
    }
    follow(&mut person, &held, FRAMES);
    person.click("Add another object");
    follow(&mut person, &held, FRAMES);
    person.click("Object A");
    person.press(Key::Home);
    person.click("Track from here");
    leave(&mut person, &held);
    let (at, _) = show_circle(&mut person, &held, 0.6);

    button(&mut person, at, true);
    person.press_with(Modifiers::COMMAND, Key::Z);
    let session = person.session();
    assert_eq!((session.chosen_object().place, session.frame()), (1, 0));
    assert!(session.object().marks.is_empty());
    assert_eq!(session.aim(), Aim::Object(Tool::Follow));
    button(&mut person, at, false);
    pass(&mut person, 0.5);
    assert_eq!(held.followed().len(), 2);
    assert!(person.session().is_settled());
}

/// Two objects, the second with a long name and followed in this many frames.
fn person_with_two<'a>(has_length: bool, count: usize) -> (Person<'a>, Held) {
    let held = Held::new();
    let mut person = Person::in_steps(STEP, LAPTOP_AT_200, Box::new(held.clone()));
    person.wait("the clip to open", |p| p.shows_video());
    if has_length {
        person.drag_on_video(Point::new(20.0, 200.0), Point::new(300.0, 200.0));
        person.type_text("1");
        person.press(Key::Enter);
    } else {
        person.click("Skip");
    }
    pass(&mut person, 1.0);
    follow(&mut person, &held, FRAMES);
    person.click("Add another object");
    follow(&mut person, &held, count);
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().name_object(1, NAME);
    pass(&mut person, 0.5);
    assert_eq!(person.session().chosen_object().name, NAME);
    (person, held)
}

/// Whoever hears the question has to know which object it is about.
#[test]
fn a_screen_reader_tells_which_object_is_asked_about() {
    let (ball, board) = (object(HERE, 15.0), object(HERE, 70.0));
    for (guess, question) in [
        (Guess::Unclear(vec![ball, board]), "Which circle is"),
        (Guess::Clear(ball), "Is this"),
    ] {
        let (mut person, held) = person_with_two(false, FRAMES);
        person.click("It went wrong here");
        leave(&mut person, &held);
        let at = rest(&mut person, HERE);
        quick_click(&mut person, at);
        held.answer(guess);
        pass(&mut person, 1.0);
        assert_eq!(aim(&person), Aim::Outline);
        let start = format!("Video. {question} {NAME}? ");
        let is_it =
            |node: &AccessKitNode<'_>| node.label().is_some_and(|label| label.starts_with(&start));
        assert!(person.window.query_by(is_it).is_some(), "{start}");
    }
}

/// The video must not move from under the pointer. How high the graph is, this only tells:
/// with a length set it gets too low when the question comes after tracking has stopped.
#[test]
fn a_question_with_a_long_name_moves_nothing_in_a_short_window() {
    let (ball, board) = (
        object(HERE, 15.0),
        object(HERE + Point::new(30.0, 0.0), 70.0),
    );
    let mut faults = Vec::new();
    for (has_length, has_stopped) in [(true, false), (true, true), (false, false), (false, true)] {
        let count = if has_stopped { 4 } else { FRAMES };
        let (mut person, held) = person_with_two(has_length, count);
        if !has_stopped {
            person.click("It went wrong here");
        }
        assert_eq!(person.session().has_stopped(), has_stopped);
        assert_eq!(person.session().step(), Step::Graph);
        leave(&mut person, &held);
        let at = rest(&mut person, HERE);
        let mut check = |person: &Person<'_>, when: &str| {
            // As a pixel on the screen of the laptop.
            let height = LAPTOP.x / LAPTOP_AT_200.x * person.graph_height();
            let moved = person.on_screen(HERE).distance(at);
            let told = format!(
                "GRAPH {height}, video moved {moved}, {when}, length {has_length}, stopped {has_stopped}"
            );
            person::tell(&told);
            if moved > 0.0 {
                faults.push(told);
            }
        };
        check(&person, "before the click");
        quick_click(&mut person, at);
        check(&person, "looking");
        held.answer(Guess::Unclear(vec![ball, board]));
        pass(&mut person, 1.0);
        words_on_show(&person, LAPTOP_AT_200, &format!("Which circle is {NAME}?"));
        check(&person, "asked");
        person.press(Key::ArrowRight);
        pass(&mut person, 1.0);
        words_on_show(&person, LAPTOP_AT_200, &format!("Is this {NAME}?"));
        check(&person, "turned to another");
    }
    assert!(faults.is_empty(), "{faults:#?}");
}
