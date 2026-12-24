//! A filming speed below that of the clip, which is more often half a number than a
//! time-lapse.

use super::*;
use eframe::egui::Rect;

const SLOWER: &str = "That's slower than the clip plays.";
const CHANGE: &str = "Change the filming speed";
const SIZES: [Vec2; 4] = [
    vec2(480.0, 320.0),
    vec2(546.0, 614.0),
    LAPTOP_AT_200,
    LAPTOP,
];

/// With a clip that plays at this many frames a second, and nothing tracked yet.
fn at_rate(size: Vec2, rate: f64) -> Person<'static> {
    let mut person = Person::with(size, Box::new(gap::Gap::at_rate(rate)));
    person.wait("the clip to open", |p| p.shows_video());
    person
}

fn video(person: &Person<'_>) -> Rect {
    let is_video = |node: &AccessKitNode<'_>| {
        node.role() == Role::Canvas && node.label().is_some_and(|name| name.starts_with("Video"))
    };
    person.window.get_by(is_video).rect()
}

fn has_button(person: &Person<'_>) -> bool {
    person.window.query_by_label(CHANGE).is_some()
}

#[test]
fn it_is_asked_about_and_one_click_leads_back_to_the_box() {
    for size in SIZES {
        for typed in ["2", "24"] {
            let when = format!("{typed} at {size}");
            let mut person = at_rate(size, 30.0);
            person.click("Skip");
            let before = video(&person);
            assert!(!person.sees("Filmed at") && !has_button(&person), "{when}");
            click_other(&mut person, "Slow motion?");
            type_slowly(&mut person, typed);
            person.press(Key::Enter);
            let words = format!("Filmed at {typed} pictures a second? {SLOWER}");
            // Only a narrow window has no room for all of it.
            let asked = format!("Filmed at {typed} pictures a second?");
            assert!(person.sees(&asked), "{when}");
            person::tell(&format!(
                "all of it is there: {} for {when}",
                person.sees(&words)
            ));
            assert!(person.sees(&words) || size.x < LAPTOP_AT_200.x, "{when}");
            assert_eq!(video(&person), before, "{when}");

            // What was typed is chosen there, so the next number takes its place.
            person.click(CHANGE);
            assert!(is_open(&person), "{when}");
            person.type_text("240");
            person.press(Key::Enter);
            assert_eq!(filmed_at(&person), Some(240.0), "{when}");
            assert!(!person.sees("Filmed at") && !has_button(&person), "{when}");
            assert_eq!(video(&person), before, "{when}");

            person.press_with(Modifiers::COMMAND, Key::Z);
            assert!(person.sees(&asked), "{when}, undone once");
            person.press_with(Modifiers::COMMAND, Key::Z);
            assert_eq!(filmed_at(&person), None, "{when}");
            assert!(!has_button(&person), "{when}, undone twice");
        }
    }
}

#[test]
fn a_speed_like_that_of_the_clip_is_not_asked_about() {
    for (rate, typed) in [
        (30.0, "30.0"),
        (30.0, "29,97"),
        (29.97, "29,97"),
        (30.2, "30.0"),
        (30.0, "240"),
    ] {
        let mut person = at_rate(LAPTOP, rate);
        person.click("Skip");
        click_other(&mut person, "Slow motion?");
        type_slowly(&mut person, typed);
        person.press(Key::Enter);
        assert!(filmed_at(&person).is_some(), "{typed}");
        assert!(!person.sees(SLOWER), "{typed} for {rate}");
    }
}

/// However it came to be set.
#[test]
fn a_speed_typed_beside_the_tape_is_asked_about_too() {
    let leave: [fn(&mut Person<'_>); 3] = [
        |person| person.press(Key::Enter),
        |person| person.press(Key::Tab),
        |person| person.click("Skip"),
    ];
    for size in [LAPTOP_AT_200, LAPTOP] {
        for leave in leave {
            let mut person = at_rate(size, 30.0);
            let before = video(&person);
            person.click("Other speed, in frames a second");
            type_slowly(&mut person, "2");
            leave(&mut person);
            assert_eq!(filmed_at(&person), Some(2.0), "at {size}");
            assert!(person.sees(SLOWER), "at {size}");
            assert_eq!(video(&person), before, "at {size}");
            person.click(CHANGE);
            person.type_text("240");
            person.press(Key::Enter);
            assert_eq!(filmed_at(&person), Some(240.0), "at {size}");
            assert!(!person.sees(SLOWER), "at {size}");
        }
    }
}

#[test]
fn a_click_outside_the_list_and_tab_are_asked_about_too() {
    let leave: [fn(&mut Person<'_>); 2] = [click_away, |person| person.press(Key::Tab)];
    for leave in leave {
        let mut person = at_rate(LAPTOP, 30.0);
        person.click("Skip");
        click_other(&mut person, "Slow motion?");
        type_slowly(&mut person, "2");
        leave(&mut person);
        assert_eq!(filmed_at(&person), Some(2.0));
        assert!(person.sees(SLOWER));
    }
}

/// The second click or press is no answer in the list that has just opened.
#[test]
fn a_double_click_or_a_held_key_opens_the_box_and_leaves_it_open() {
    let mut person = at_rate(LAPTOP, 30.0);
    person.click("Skip");
    click_other(&mut person, "Slow motion?");
    type_slowly(&mut person, "2");
    person.press(Key::Enter);
    let at = person.find(CHANGE);
    double_click(&mut person, at);
    person.look();
    assert!(is_open(&person));
    person.press(Key::Escape);
    assert!(!is_open(&person));

    person.tab_to(CHANGE);
    for repeat in [false, true, true, true] {
        person.window.event(Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: Modifiers::NONE,
        });
        person.look();
    }
    assert!(is_open(&person));
    person.window.event(Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    person.look();
    person.type_text("240");
    person.press(Key::Enter);
    assert_eq!(filmed_at(&person), Some(240.0));
}

/// It is wrong by the same factor in every number, so it stays beside them, and the graph
/// keeps the height that it has to have.
#[test]
fn it_stays_in_sight_beside_the_graph() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        assert!(!person.sees(SLOWER), "at {size}");
        click_other(&mut person, "Filmed at normal speed");
        type_slowly(&mut person, "24");
        person.press(Key::Enter);
        for curve in [None, Some("Straight line"), Some("Parabola")] {
            if let Some(curve) = curve {
                person.click(curve);
            }
            assert!(has_button(&person), "{curve:?} at {size}");
            let is_it = |node: &AccessKitNode<'_>| {
                node.role() == Role::Label && node.value().is_some_and(|v| v.contains(SLOWER))
            };
            // Once, and all of it.
            let place = person.window.get_by(is_it).rect();
            let all = person.window.ctx.content_rect();
            assert!(all.contains_rect(place), "{place:?} at {size}");
            let height = LAPTOP.x / size.x * person.graph_height();
            person::tell(&format!("graph {height} with {curve:?} at {size}"));
            assert!(height >= 250.0, "{height} with {curve:?} at {size}");
        }
        person.click(CHANGE);
        assert!(is_open(&person), "at {size}");
        person.type_text("240");
        person.press(Key::Enter);
        assert_eq!(filmed_at(&person), Some(240.0), "at {size}");
        assert!(!person.sees(SLOWER) && !has_button(&person), "at {size}");
    }
}

#[test]
fn a_project_that_is_opened_again_is_asked_about_too() {
    let folder = new_folder("slower");
    let file = folder.join("throw.motion");
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    click_other(&mut person, "Filmed at normal speed");
    type_slowly(&mut person, "2");
    person.press(Key::Enter);
    person.press_with(Modifiers::COMMAND, Key::S);
    let question = person.question();
    person.answer(question, &file);
    person.wait("saving", |p| !p.session().is_unsaved());

    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(filmed_at(&person), Some(2.0));
    assert!(person.sees(SLOWER) && has_button(&person));
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}
