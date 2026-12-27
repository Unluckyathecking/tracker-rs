//! What is saved and changed, without a window.

use super::model::{Drawings, KEY, Kind, frames, moved, some_frames, typed_frames};
use super::*;
use crate::model::testing::{self, FRAMES};
use crate::tools::all;

const A: Point = Point::new(100.0, 100.0);
const B: Point = Point::new(200.0, 150.0);

fn arrow() -> Figure {
    Kind::Arrow.between(A, B).unwrap()
}

fn with_arrow() -> Session {
    let mut session = testing::session();
    Drawings::add(&mut session, arrow(), Colour::Pink).unwrap();
    session
}

fn only(session: &Session) -> Drawing {
    let mut all = Drawings::of(session).unwrap().all;
    assert_eq!(all.len(), 1);
    all.remove(0)
}

#[test]
fn each_change_is_one_step_to_undo() {
    let mut session = with_arrow();
    let mut before = vec![Drawings::default(), Drawings::of(&session).unwrap()];
    let when = When::Frames { first: 3, last: 9 };
    Drawings::set_colour(&mut session, 1, Colour::Blue).unwrap();
    before.push(Drawings::of(&session).unwrap());
    Drawings::set_when(&mut session, 1, when).unwrap();
    session.settle();
    before.push(Drawings::of(&session).unwrap());
    for to in [10.0, 20.0, 30.0] {
        let figure = moved(&session, &arrow(), Point::new(to, 0.0));
        Drawings::move_to(&mut session, 1, figure).unwrap();
    }
    session.settle();
    assert_eq!(only(&session).figure.places()[0], Point::new(130.0, 100.0));
    before.push(Drawings::of(&session).unwrap());
    Drawings::delete(&mut session, 1).unwrap();
    for state in before.into_iter().rev() {
        session.undo();
        assert_eq!(Drawings::of(&session).unwrap(), state);
    }
    assert!(!session.project().tools.contains_key(KEY));
}

#[test]
fn a_number_is_not_used_again_while_a_later_one_is_there() {
    let mut session = with_arrow();
    let add = |s: &mut Session| Drawings::add(s, arrow(), Colour::White);
    assert_eq!((add(&mut session), add(&mut session)), (Ok(2), Ok(3)));
    Drawings::delete(&mut session, 2).unwrap();
    assert_eq!(add(&mut session), Ok(4));
}

#[test]
fn there_is_a_limit_to_how_many() {
    let mut session = testing::session();
    let add = |s: &mut Session| Drawings::add(s, arrow(), Colour::White);
    for _ in 0..50 {
        add(&mut session).unwrap();
    }
    let before = session.project().clone();
    assert!(add(&mut session).unwrap_err().contains("Delete one"));
    assert_eq!(session.project(), &before);
    // A file with more is refused as well.
    let mut drawings = Drawings::of(&session).unwrap();
    drawings.all.push(Drawing {
        number: 51,
        ..drawings.all[0].clone()
    });
    session.set_part(KEY, "", &drawings).unwrap();
    assert!(Drawings::of(&session).is_err());
}

#[test]
fn all_of_it_moves_and_stays_on_the_picture() {
    let session = testing::session();
    let far = |x: f64, y: f64| moved(&session, &arrow(), Point::new(x, y));
    let ends = |x: f64, y: f64| [Point::new(x, y), Point::new(x + 100.0, y + 50.0)];
    for (figure, expected) in [
        (far(5.0, -5.0), ends(105.0, 95.0)),
        (far(-1e6, -1e6), ends(0.0, 0.0)),
        (far(1e6, 1e6), ends(540.0, 430.0)),
    ] {
        assert_eq!(figure.places(), expected);
    }
}

#[test]
fn words_have_to_be_there_and_are_cut() {
    let mut session = testing::session();
    let words = "ramp, 20°".to_owned();
    let number = Drawings::add(&mut session, Figure::Text { at: A, words }, Colour::White);
    let number = number.unwrap();
    let before = session.project().clone();
    let mut type_words = |typed: &str| {
        Drawings::type_words(&mut session, number, typed, "ramp, 20°").unwrap();
        session.project().clone()
    };
    type_words("ra");
    // None at all bring back those from before.
    assert_eq!(type_words("  \n "), before);
    type_words(&"é".repeat(500));
    let words = only(&session).figure;
    assert_eq!(words.words().unwrap().chars().count(), 60);
    // All that was typed is one step.
    session.settle();
    session.undo();
    assert_eq!(session.project(), &before);
}

#[test]
fn frames_that_are_typed_are_checked() {
    let session = testing::session();
    let typed = |first: &str, last: &str| typed_frames(&session, &[first.into(), last.into()]);
    assert_eq!(typed("3", " 9 "), Ok(When::Frames { first: 3, last: 9 }));
    assert_eq!(typed("7", "7"), Ok(When::Frames { first: 7, last: 7 }));
    for (first, last) in [
        ("", "9"),
        ("3", "60"),
        ("-1", "9"),
        ("1 5", "20"),
        ("9", "3"),
    ] {
        assert!(typed(first, last).unwrap_err().ends_with('.'));
    }
}

/// With one frame, "from one to another" would turn into "only this one".
#[test]
fn frames_to_begin_with_are_more_than_one() {
    let mut session = testing::session();
    let mut at = |frame: usize| {
        session.show(frame);
        some_frames(&session)
    };
    let end = FRAMES - 1;
    let frames = |first, last| When::Frames { first, last };
    assert_eq!((at(0), at(10)), (frames(0, end), frames(10, end)));
    assert_eq!(at(end), frames(end - 1, end));
}

#[test]
fn which_frames_is_said_in_words() {
    assert_eq!(frames(When::WholeClip), "the whole clip");
    assert_eq!(frames(When::Frames { first: 4, last: 4 }), "only frame 4");
    let some = When::Frames { first: 4, last: 8 };
    assert_eq!(frames(some), "frames 4 to 8");
}

/// Nothing is measured from them, so nothing but the drawings may change.
#[test]
fn drawings_add_nothing_to_the_table_or_the_graph() {
    let mut session = testing::followed(0..0);
    let table = session.table_text();
    Drawings::add(&mut session, arrow(), Colour::White).unwrap();
    let tool = DrawOnVideo::default();
    assert!(tool.columns(&session).is_empty() && tool.graph_lines(&session).is_empty());
    assert!(tool.estimates(&session).is_none() && tool.effect(&session).is_none());
    assert_eq!(session.table_text(), table);
    assert_eq!(tool.drawings(&session).len(), 1);
}

/// The words that other tools are found by, and that this one has in it too. A person at the
/// window tries those that mean something in `tests/drawings.rs`.
#[test]
fn few_words_of_other_tools_are_words_of_this_one() {
    let (own, others): (Vec<_>, Vec<_>) = all().into_iter().partition(|tool| tool.key() == KEY);
    let own = &own[0];
    let own = format!("{} {} {}", own.name(), own.search(), own.about()).to_lowercase();
    let mut shared: Vec<String> = others
        .iter()
        .flat_map(|tool| {
            let words = format!("{} {}", tool.name(), tool.search()).to_lowercase();
            let words = words.split_whitespace().filter(|word| own.contains(word));
            words.map(Into::into).collect::<Vec<_>>()
        })
        .collect();
    shared.sort();
    shared.dedup();
    assert_eq!(shared, ["and", "line", "the", "video", "with"]);
}
