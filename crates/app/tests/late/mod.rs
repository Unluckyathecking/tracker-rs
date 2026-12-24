//! Pictures that come while the button is down on the video.

use super::*;
use eframe::egui::{Event, PointerButton};
use gap::Gap;
use serde::Deserialize;
use std::cell::Cell;
use std::collections::VecDeque;
use std::rc::Rc;
use tracker_app::model::{Engine, Job, News};

const HERE: Point = Point { x: 10.0, y: 10.0 };
const THERE: Point = Point { x: 50.0, y: 40.0 };
/// The places of the pointer after the button goes down, as parts of the way.
const WAY: [f32; 3] = [0.3, 0.7, 1.0];

/// After the first picture, the others come only when they are let through.
struct Late {
    clip: Gap,
    late: VecDeque<News>,
    is_through: Rc<Cell<bool>>,
}

impl Engine for Late {
    fn start(&mut self, job: Job) {
        self.clip.start(job);
    }

    fn news(&mut self) -> Option<News> {
        if self.is_through.get()
            && let Some(news) = self.late.pop_front()
        {
            return Some(news);
        }
        while let Some(news) = self.clip.news() {
            let is_late = match &news {
                News::Picture(picture) => picture.frame > 0,
                News::Shown { .. } => true,
                _ => false,
            };
            if self.is_through.get() || !is_late {
                return Some(news);
            }
            self.late.push_back(news);
        }
        None
    }
}

/// The second frame has been asked for, and the first is still on the screen. The
/// picture comes when the cell says so.
fn waiting_for_a_picture() -> (Person<'static>, Rc<Cell<bool>>) {
    let is_through = Rc::new(Cell::new(false));
    let engine = Late {
        clip: Gap::new(),
        late: VecDeque::new(),
        is_through: is_through.clone(),
    };
    let mut person = Person::with(LAPTOP, Box::new(engine));
    person.wait("the clip to open", |p| p.shows_video());
    person.press(Key::ArrowRight);
    assert_eq!(person.session().frame(), 1);
    assert!(!person.window.state().is_up_to_date());
    (person, is_through)
}

fn button(person: &mut Person<'_>, at: Point, pressed: bool) {
    let pos = person.on_screen(at);
    person.window.event(Event::PointerMoved(pos));
    person.window.event(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    person.window.step();
}

/// Drag from the one place to the other. The picture comes after so many movements.
fn drag_with_a_picture(person: &mut Person<'_>, is_through: &Cell<bool>, comes_after: usize) {
    button(person, HERE, true);
    let (from, to) = (person.on_screen(HERE), person.on_screen(THERE));
    for (k, part) in WAY.into_iter().enumerate() {
        is_through.set(k >= comes_after);
        let at = from.lerp(to, part);
        person.window.event(Event::PointerMoved(at));
        person.window.step();
    }
    is_through.set(true);
    person.window.step();
}

/// The line on show is between the two places.
fn has_line(person: &Person<'_>) -> bool {
    let line = person.session().line();
    line.is_some_and(|(a, b)| a.distance(HERE) < 0.5 && b.distance(THERE) < 0.5)
}

/// What the tape measure saves of each tape.
#[derive(Default, Deserialize)]
struct Tapes {
    all: Vec<Tape>,
}

#[derive(Deserialize)]
struct Tape {
    from: Point,
    to: Point,
}

fn take_tape(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("ruler");
    person.press(Key::Enter);
    assert_eq!(person.session().aim(), Aim::InHand);
}

/// There is one tape, between the two places.
fn assert_tape(person: &Person<'_>) {
    let tapes: Tapes = person.session().part("tape").unwrap();
    let [Tape { from, to }] = tapes.all[..] else {
        panic!("{} tapes", tapes.all.len());
    };
    let is_right = from.distance(HERE) < 0.01 && to.distance(THERE) < 0.01;
    assert!(is_right, "{from:?} to {to:?}");
}

#[test]
fn a_tape_ends_where_the_button_is_let_go() {
    for comes_after in 0..=WAY.len() {
        let (mut person, is_through) = waiting_for_a_picture();
        person.click("Skip");
        take_tape(&mut person);

        drag_with_a_picture(&mut person, &is_through, comes_after);
        // Another picture would change what the pointer is on.
        let stayed = !person.window.state().is_up_to_date();
        button(&mut person, THERE, false);
        person.look();
        assert!(person.window.state().is_up_to_date(), "{comes_after}");

        assert_tape(&person);
        assert!(stayed, "{comes_after}");
    }
}

/// It sets the scale of everything.
#[test]
fn the_line_ends_where_the_button_is_let_go() {
    for comes_after in 0..=WAY.len() {
        let (mut person, is_through) = waiting_for_a_picture();
        drag_with_a_picture(&mut person, &is_through, comes_after);
        button(&mut person, THERE, false);
        person.look();
        assert!(person.window.state().is_up_to_date(), "{comes_after}");
        let line = person.session().line();
        assert!(has_line(&person), "{line:?}, {comes_after}");
    }
}

#[test]
fn the_line_goes_from_one_click_to_the_other() {
    // During the first click, between the two, and during the second.
    for comes in 0..3 {
        let (mut person, is_through) = waiting_for_a_picture();
        for (k, at) in [HERE, THERE].into_iter().enumerate() {
            button(&mut person, at, true);
            is_through.set(2 * k >= comes);
            person.window.step();
            button(&mut person, at, false);
            is_through.set(2 * k + 1 >= comes);
            person.look();
        }
        assert!(person.window.state().is_up_to_date(), "{comes}");
        let line = person.session().line();
        assert!(has_line(&person), "{line:?}, {comes}");
    }
}

/// The pointer means nothing out there, but the drag goes on when it comes back.
#[test]
fn the_picture_stays_when_a_drag_leaves_the_window() {
    let (mut person, is_through) = waiting_for_a_picture();
    person.click("Skip");
    take_tape(&mut person);
    button(&mut person, HERE, true);
    let to = person.on_screen(THERE);
    for event in [
        Event::PointerMoved(person.on_screen(HERE).lerp(to, 0.7)),
        Event::PointerGone,
    ] {
        person.window.event(event);
        person.window.step();
    }
    is_through.set(true);
    person.window.step();
    person.window.event(Event::PointerMoved(to));
    person.window.step();
    assert!(!person.window.state().is_up_to_date());
    button(&mut person, THERE, false);
    person.look();
    assert!(person.window.state().is_up_to_date());
    assert_tape(&person);
}

/// A handle has the button then, and not the video under it.
#[test]
fn the_picture_stays_while_a_handle_is_held() {
    for (is_tape, name) in [
        (false, "Second end of the line"),
        (true, "Tape 1, second end"),
    ] {
        let (mut person, is_through) = waiting_for_a_picture();
        if is_tape {
            person.click("Skip");
            take_tape(&mut person);
        }
        let short = Point::new(40.0, 20.0);
        person.drag_on_video(HERE, short);
        assert!(person.on_screen(short).distance(person.find(name)) < 1.0);
        button(&mut person, short, true);
        is_through.set(true);
        person.window.step();
        let to = person.on_screen(THERE);
        person.window.event(Event::PointerMoved(to));
        person.window.step();
        assert!(!person.window.state().is_up_to_date(), "{name}");
        button(&mut person, THERE, false);
        person.look();
        assert!(person.window.state().is_up_to_date(), "{name}");
        if is_tape {
            assert_tape(&person);
        } else {
            assert!(has_line(&person));
        }
    }
}

/// Nobody hears of the release then, so the next press is a new one.
#[test]
fn another_window_lets_go_of_the_picture() {
    let (mut person, is_through) = waiting_for_a_picture();
    person.click("Skip");
    take_tape(&mut person);
    button(&mut person, HERE, true);
    let to = person.on_screen(THERE);
    person.window.event(Event::PointerMoved(to));
    person.window.step();
    person.window.event(Event::WindowFocused(false));
    is_through.set(true);
    person.look();
    assert!(person.window.state().is_up_to_date());
    person.window.event(Event::WindowFocused(true));
    person.look();
    person.drag_on_video(HERE, THERE);
    assert_tape(&person);
}

/// Opens its clip again when it is told to.
struct Again {
    clip: Gap,
    is_told: Rc<Cell<bool>>,
}

impl Engine for Again {
    fn start(&mut self, job: Job) {
        self.clip.start(job);
    }

    fn news(&mut self) -> Option<News> {
        if self.is_told.take() {
            self.clip = Gap::new();
        }
        self.clip.news()
    }
}

fn waiting_for_another_clip() -> (Person<'static>, Rc<Cell<bool>>) {
    let is_told = Rc::new(Cell::new(false));
    let engine = Again {
        clip: Gap::new(),
        is_told: is_told.clone(),
    };
    let mut person = Person::with(LAPTOP, Box::new(engine));
    person.wait("the clip to open", |p| p.shows_video());
    (person, is_told)
}

#[test]
fn a_clip_opened_while_the_button_is_down_shows_its_picture() {
    let (mut person, is_told) = waiting_for_another_clip();
    button(&mut person, HERE, true);
    is_told.set(true);
    person.look();
    assert!(!is_told.get() && person.shows_video());
}

#[test]
fn a_press_ends_when_another_clip_opens() {
    for is_drag in [false, true] {
        let (mut person, is_told) = waiting_for_another_clip();
        button(&mut person, HERE, true);
        let ends = [HERE, THERE].map(|at| person.on_screen(at));
        if is_drag {
            person
                .window
                .event(Event::PointerMoved(ends[0].lerp(ends[1], 0.5)));
            person.window.step();
            assert!(person.session().line().is_some());
        }
        is_told.set(true);
        person.look();
        assert_eq!(person.session().line(), None);
        let end = if is_drag { THERE } else { HERE };
        button(&mut person, end, false);
        person.look();
        assert_eq!(person.session().line(), None);
        assert!(!person.sees("Click the other end."));
        person.drag_on_video(HERE, THERE);
        assert!(has_line(&person));
    }
}

/// Ways to click on the video.
#[derive(Clone, Copy, Debug)]
enum Click {
    Press,
    /// Down and up between two frames.
    Tap,
    Key(Key),
    /// By a screen reader.
    Asked,
}

/// The picture gets there with the click, which was meant for the one before.
#[test]
fn a_click_is_for_the_picture_that_was_seen() {
    for click in [
        Click::Press,
        Click::Tap,
        Click::Key(Key::Enter),
        Click::Key(Key::Space),
        Click::Asked,
    ] {
        let (mut person, is_through) = waiting_for_a_picture();
        person.click("Skip");
        person.click("Mark by hand");
        let pos = person.on_screen(HERE);
        let press = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        if matches!(click, Click::Press | Click::Tap) {
            person.window.event(Event::PointerMoved(pos));
            person.window.step();
        } else {
            person.tab_to("Video. ");
        }
        assert!(!person.window.state().is_up_to_date(), "{click:?}");
        is_through.set(true);
        match click {
            Click::Press => person.window.event(press(true)),
            Click::Tap => {
                // Events that are queued would each get a frame of their own.
                let events = &mut person.window.input_mut().events;
                events.extend([press(true), press(false)]);
            }
            Click::Key(key) => person.window.key_down(key),
            Click::Asked => person.window.get_by_role(Role::Canvas).click_accesskit(),
        }
        person.window.step();
        if matches!(click, Click::Press) {
            person.window.event(press(false));
        }
        person.look();
        let marks = &person.session().object().marks;
        assert_eq!(marks.keys().collect::<Vec<_>>(), [&0], "{click:?}");
    }
}

#[test]
fn a_click_is_for_the_picture_it_began_on() {
    let (mut person, is_through) = waiting_for_a_picture();
    person.click("Skip");
    person.click("Mark by hand");
    button(&mut person, HERE, true);
    is_through.set(true);
    person.window.step();
    button(&mut person, HERE, false);
    person.look();
    let marks = &person.session().object().marks;
    assert_eq!(marks.keys().collect::<Vec<_>>(), [&0]);
}
