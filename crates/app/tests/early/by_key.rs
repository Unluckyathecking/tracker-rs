//! A slow computer hears of several keys at once. Each has to do what it would have
//! done alone.

use super::*;

/// Where the cross starts.
const MIDDLE: Point = Point { x: 32.0, y: 24.0 };

/// Marking by hand, with the keyboard on the video and the cross on the screen.
fn by_key(is_slow: bool) -> Person<'static> {
    let mut person = marking_with(is_slow);
    person.tab_to("Video. ");
    draw(&mut person);
    person
}

fn marked_in_the_middle(person: &Person<'_>) -> bool {
    let marks = &person.session().object().marks;
    marks.len() == 1 && marks[&0].pixel.distance(MIDDLE) < 1e-6
}

#[test]
fn arrows_after_enter_do_not_move_its_point() {
    for is_slow in [false, true] {
        let mut person = by_key(is_slow);
        let mut keys = vec![key(Key::Enter)];
        keys.extend(vec![key(Key::ArrowRight); 10]);
        at_once(&mut person, keys);
        person.look();
        assert!(marked_in_the_middle(&person));
        assert_eq!(lost(&person), 0);
        // They still move the cross, for the next one.
        draw(&mut person);
        person.press(Key::Enter);
        let next = person.session().object().marks[&1].pixel;
        assert!((next - MIDDLE).distance(Point::new(10.0, 0.0)) < 1e-6);
    }
}

#[test]
fn a_second_enter_is_said_to_be_lost() {
    for is_slow in [false, true] {
        let mut person = by_key(is_slow);
        at_once(&mut person, vec![key(Key::Enter); 2]);
        person.look();
        assert!(marked_in_the_middle(&person));
        assert_eq!(lost(&person), 1);
    }
}

/// These take the keyboard or the cross away.
#[test]
fn enter_counts_whatever_comes_right_after_it() {
    let away = pos2(3.0, 3.0);
    let after = [
        vec![Event::PointerMoved(away)],
        clicking(away),
        vec![key(Key::Tab)],
        vec![key(Key::Escape)],
    ];
    for is_slow in [false, true] {
        for next in &after {
            let mut person = by_key(is_slow);
            let events = [vec![key(Key::Enter)], next.clone()].concat();
            at_once(&mut person, events);
            person.look();
            assert!(marked_in_the_middle(&person), "{is_slow} {next:?}");
            assert_eq!(lost(&person), 0, "{is_slow} {next:?}");
        }
    }
}

/// Nobody knows where the cross is then.
#[test]
fn enter_does_not_count_before_the_cross_can_be_seen() {
    let mut person = marking();
    person.tab_to("Video. ");
    person.press(Key::Enter);
    assert!(marked(&person).is_empty());
    assert_eq!(lost(&person), 1);
    draw(&mut person);
    person.press(Key::Enter);
    assert!(marked_in_the_middle(&person));

    for is_slow in [false, true] {
        let mut person = by_key(is_slow);
        let away = Event::PointerMoved(pos2(3.0, 3.0));
        at_once(&mut person, vec![away, key(Key::Enter)]);
        person.look();
        assert!(marked(&person).is_empty());
        assert_eq!(lost(&person), 1);
    }
}

/// The keyboard tells a key that is held down from one pressed again.
fn press_right(times: usize, is_held: bool) -> Vec<Event> {
    let down = key(Key::ArrowRight);
    let mut up = down.clone();
    if let Event::Key { pressed, .. } = &mut up {
        *pressed = false;
    }
    let one = if is_held { vec![down] } else { vec![down, up] };
    vec![one; times].concat()
}

/// The steps of a key held down cannot be counted, so the cross has to be seen first.
#[test]
fn enter_waits_for_the_cross_after_an_arrow_key_was_held_down() {
    for is_held in [false, true] {
        let mut person = by_key(true);
        let events = [press_right(3, is_held), vec![key(Key::Enter)]].concat();
        at_once(&mut person, events);
        person.look();
        assert_eq!(marked(&person).len(), usize::from(!is_held));
        assert_eq!(lost(&person), usize::from(is_held));
        if is_held {
            draw(&mut person);
            person.press(Key::Enter);
        }
        let mark = person.session().object().marks[&0].pixel;
        assert!((mark - MIDDLE).distance(Point::new(3.0, 0.0)) < 1e-6);
    }
}
