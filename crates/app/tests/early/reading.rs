//! The words about a lost click take room above the video. In a small window the video
//! moves when they go, and it must not do that under a button that is down.

use super::*;

/// One frame is marked in a small window. Then something was done too early, and the
/// person has read about it.
fn told_to_do_it_again(is_done: bool) -> Person<'static> {
    let mut person = Person::with(LAPTOP_AT_200, Box::new(Gap::new()));
    person.window.state_mut().watch(slowly);
    person.wait("the clip to open", |p| p.shows_video());
    person.click("Skip");
    person.click("Mark by hand");
    draw(&mut person);
    click(&mut person, HERE);
    if is_done {
        draw(&mut person);
        person.click("Done");
        draw(&mut person);
        person.press(Key::PageUp);
        person.drag_on_video(HERE, THERE);
    } else {
        click(&mut person, THERE);
    }
    assert_eq!(marked(&person), [0]);
    // The picture comes, and then the words.
    for _ in 0..3 {
        draw(&mut person);
    }
    assert!(says(&person, AGAIN));
    sleep(Duration::from_secs(2));
    person
}

const AGAIN: &str = "Now do that again.";

/// Long enough for the picture to move, and for that to be on the screen.
fn hold_on(person: &mut Person<'_>) {
    for _ in 0..3 {
        draw(person);
        assert!(says(person, AGAIN), "they stay while the button is down");
    }
}

#[test]
fn a_click_counts_after_the_words_have_been_read() {
    let mut person = told_to_do_it_again(false);
    let at = person.on_screen(THERE);
    move_to(&mut person, at);
    at_once(&mut person, vec![button(at, true)]);
    hold_on(&mut person);
    at_once(&mut person, vec![button(at, false)]);
    person.look();
    assert_eq!(marked(&person), [0, 1]);
    let mark = person.session().object().marks[&1].pixel;
    assert!(mark.distance(THERE) < 1.0, "{mark:?}");
    assert!(!says(&person, AGAIN));
}

#[test]
fn a_handle_moves_after_the_words_have_been_read() {
    let mut person = told_to_do_it_again(true);
    let zero = |person: &Person<'_>| person.session().project().zero().place;
    assert!(zero(&person).distance(HERE) < 1.0);
    let (from, to) = (person.on_screen(HERE), person.on_screen(THERE));
    take_hold(&mut person, from, to);
    hold_on(&mut person);
    move_to(&mut person, to);
    at_once(&mut person, vec![button(to, false)]);
    person.look();
    assert!(zero(&person).distance(HERE) > 5.0);
    assert!(!says(&person, AGAIN));
}
