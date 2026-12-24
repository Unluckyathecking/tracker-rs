//! A press on the video while a menu is open. It is for the menu, whatever has been chosen
//! for a click there.

use super::*;
use eframe::egui::Order;
use tracker_app::model::Step;
use tracker_core::project::Project;

const THERE: Point = Point { x: 60.0, y: 70.0 };
const HALF_DRAWN: &str = "Click the other end.";

/// With this chosen for a click on the video.
fn person_with<'a>(what: &str) -> (Person<'a>, Held) {
    let (mut person, held) = person_at(LAPTOP);
    match what {
        "Track it" => {}
        "Mark by hand" => person.click(what),
        "Add point" | "Move point" | "zero" => {
            person.click("Mark by hand");
            for _ in 0..3 {
                person.click_on_video(HERE);
            }
            person.click("Done");
            match what {
                "Move point" => person.press(Key::ArrowLeft),
                "zero" => return (person, held),
                _ => {}
            }
            person.click(what);
        }
        "length" => {
            let desk = &mut person.window.state_mut().desk;
            desk.session_mut().unwrap().go_to(Step::Length);
            person.look();
        }
        "tape" => {
            person.click("Tools");
            person.type_text("ruler");
            person.press(Key::Enter);
            assert_eq!(aim(&person), Aim::InHand);
        }
        _ => panic!("{what}"),
    }
    (person, held)
}

/// All that a press on the video can change.
#[derive(Debug, PartialEq)]
struct State {
    project: Project,
    frame: usize,
    aim: Aim,
    can_undo: Option<&'static str>,
    line: Option<(Point, Point)>,
    is_half_drawn: bool,
    asked_at: Option<Point>,
}

fn state(person: &Person<'_>) -> State {
    let session = person.session();
    State {
        project: session.project().clone(),
        frame: session.frame(),
        aim: session.aim(),
        can_undo: session.can_undo(),
        line: session.line(),
        is_half_drawn: person.sees(HALF_DRAWN),
        asked_at: session.asked_at(),
    }
}

/// What has come of a press that should have done nothing, and whether one Undo takes it
/// back.
fn harm(person: &mut Person<'_>, before: &State) -> Option<String> {
    let now = state(person);
    if now == *before {
        return None;
    }
    let places = |state: &State| {
        let marks = &state.project.objects[0].marks;
        let places = marks.iter().map(|(frame, mark)| (*frame, mark.pixel));
        places.collect::<Vec<_>>()
    };
    let (old, new) = (places(before), places(&now));
    let put: Vec<_> = new.into_iter().filter(|mark| !old.contains(mark)).collect();
    person.press_with(Modifiers::COMMAND, Key::Z);
    let is_back = state(person).project == before.project;
    Some(format!(
        "points put {put:?}, frame {} -> {}, line {:?}, half drawn {}, asked at {:?}, Undo \
         says {:?}, one Undo brings the project back: {is_back}",
        before.frame, now.frame, now.line, now.is_half_drawn, now.asked_at, now.can_undo
    ))
}

fn is_open(person: &Person<'_>) -> bool {
    let item = person.window.query_by_label("Keyboard shortcuts");
    item.is_some()
}

fn open_menu(person: &mut Person<'_>) {
    person.click("Menu");
    pass(person, 0.6);
    assert!(is_open(person));
}

/// The menu must not be over the place, or the press would be on the menu.
fn place(person: &Person<'_>, at: Point) -> Pos2 {
    let at = person.on_screen(at);
    let layer = person.window.ctx.layer_id_at(at);
    assert!(layer.is_none_or(|layer| layer.order == Order::Background));
    at
}

fn click(person: &mut Person<'_>, at: Point, by_touch: bool) {
    let at = place(person, at);
    if by_touch {
        tap_at(person, at);
    } else {
        move_to(person, at);
        quick_click(person, at);
    }
}

fn drag(person: &mut Person<'_>, from: Point, to: Point, by_touch: bool) {
    let (from, to) = (place(person, from), person.on_screen(to));
    move_to(person, from);
    button(person, from, true);
    for part in [0.2, 0.4, 0.6, 0.8, 1.0] {
        move_to(person, from.lerp(to, part));
    }
    button(person, to, false);
    if by_touch {
        person.window.event(Event::PointerGone);
        person.window.step();
    }
}

/// Whether a line or a tape goes from the one place to the other.
fn is_drawn(person: &Person<'_>, what: &str) -> bool {
    if what == "tape" {
        return person.session().project().tools.len() == 1;
    }
    let line = person.session().line();
    line.is_some_and(|(a, b)| a.distance(HERE) < 1.0 && b.distance(THERE) < 1.0)
}

/// Click as if there had never been a menu.
fn click_as_usual(person: &mut Person<'_>, what: &str, by_touch: bool) {
    let before = state(person);
    match what {
        "length" | "tape" => {
            click(person, HERE, by_touch);
            pass(person, 0.6);
            click(person, THERE, by_touch);
            assert!(is_drawn(person, what), "{what}, touch {by_touch}");
        }
        "Track it" => {
            click(person, THERE, by_touch);
            let asked = person.session().asked_at().expect("a place asked about");
            assert!(asked.distance(THERE) < 1.0, "{asked:?}");
        }
        _ => {
            click(person, THERE, by_touch);
            let mark = person.session().object().marks[&before.frame];
            assert!(mark.pixel.distance(THERE) < 1.0, "{what}: {:?}", mark.pixel);
        }
    }
}

#[test]
fn a_click_that_closes_a_menu_does_nothing_else() {
    let all = [
        "Mark by hand",
        "Move point",
        "Add point",
        "length",
        "tape",
        "Track it",
    ];
    let mut harms = Vec::new();
    for what in all {
        for by_touch in [false, true] {
            let (mut person, _held) = person_with(what);
            let before = state(&person);
            open_menu(&mut person);
            assert_eq!(state(&person), before, "{what}");
            click(&mut person, THERE, by_touch);
            assert!(!is_open(&person), "{what}, touch {by_touch}");
            if let Some(harm) = harm(&mut person, &before) {
                harms.push(format!("{what}, touch {by_touch}: {harm}"));
                continue;
            }
            // So is the rest of a double click.
            click(&mut person, THERE, by_touch);
            assert_eq!(state(&person), before, "{what}, touch {by_touch}, twice");
            pass(&mut person, 0.6);
            click_as_usual(&mut person, what, by_touch);
        }
    }
    assert!(harms.is_empty(), "\n{}", harms.join("\n"));
}

/// The menu stays, as egui closes it only on a click.
#[test]
fn a_drag_that_begins_while_a_menu_is_open_does_nothing() {
    let mut harms = Vec::new();
    for what in ["length", "tape", "Track it", "Mark by hand", "zero"] {
        for by_touch in [false, true] {
            let (mut person, _held) = person_with(what);
            let from = match what {
                "zero" => person.session().project().zero().place,
                _ => HERE,
            };
            let before = state(&person);
            open_menu(&mut person);
            drag(&mut person, from, THERE, by_touch);
            if let Some(harm) = harm(&mut person, &before) {
                harms.push(format!("{what}, touch {by_touch}: {harm}"));
                continue;
            }
            if is_open(&person) {
                click(&mut person, THERE, by_touch);
            }
            assert!(!is_open(&person));
            pass(&mut person, 0.6);
            assert_eq!(state(&person), before, "{what}, touch {by_touch}");
            drag(&mut person, from, THERE, by_touch);
            match what {
                "length" | "tape" => assert!(is_drawn(&person, what), "{what}"),
                "zero" => assert_ne!(person.session().project(), &before.project),
                _ => {}
            }
        }
    }
    assert!(harms.is_empty(), "\n{}", harms.join("\n"));
}

#[test]
fn tracking_goes_on_after_a_click_that_closes_a_menu() {
    for by_touch in [false, true] {
        let (mut person, held) = person_at(LAPTOP);
        let (at, _) = show_circle(&mut person, &held, 0.6);
        quick_click(&mut person, at);
        assert!(person.session().is_following());
        open_menu(&mut person);
        let before = state(&person);
        click(&mut person, THERE, by_touch);
        assert!(!is_open(&person) && person.session().is_following());
        assert_eq!(state(&person), before);
    }
}

#[test]
fn escape_closes_a_menu_before_it_ends_anything_else() {
    for what in ["Mark by hand", "Move point", "Add point", "tape", "run"] {
        let (mut person, held) = person_with(if what == "run" { "Track it" } else { what });
        if what == "run" {
            let (at, _) = show_circle(&mut person, &held, 0.6);
            quick_click(&mut person, at);
        }
        let now = |person: &Person<'_>| (state(person), person.session().is_following());
        open_menu(&mut person);
        let before = now(&person);
        assert_eq!(before.1, what == "run");
        person.press(Key::Escape);
        assert!(!is_open(&person), "{what}");
        assert_eq!(now(&person), before, "{what}");
        person.press(Key::Escape);
        let after = now(&person);
        assert!(
            !after.1 && (what == "run" || after.0.aim != before.0.aim),
            "{what}"
        );
    }
}

#[test]
fn what_escape_does_while_a_menu_is_open() {
    for what in ["Mark by hand", "Move point", "Add point", "tape", "run"] {
        let (mut person, held) = person_with(if what == "run" { "Track it" } else { what });
        if what == "run" {
            let (at, _) = show_circle(&mut person, &held, 0.6);
            quick_click(&mut person, at);
        }
        let run = person.session().is_following();
        open_menu(&mut person);
        let before = aim(&person);
        person.press(Key::Escape);
        let (open, now) = (is_open(&person), aim(&person));
        let still = person.session().is_following();
        person::tell(&format!(
            "ESCAPE {what}: menu open {open}, {before:?} -> {now:?}, tracking {run} -> {still}"
        ));
    }
}
