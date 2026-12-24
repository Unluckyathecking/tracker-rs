//! What is drawn to tell which circle is meant.

use super::*;
use eframe::egui::{Color32, Rect, Role, Shape, accesskit::Live};

fn shapes(person: &Person<'_>) -> Vec<Shape> {
    fn open(shape: &Shape, all: &mut Vec<Shape>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| open(shape, all)),
            shape => all.push(shape.clone()),
        }
    }
    let mut all = Vec::new();
    for clipped in &person.window.output().shapes {
        open(&clipped.shape, &mut all);
    }
    all
}

/// Middle and radius of each full circle that is only an edge.
fn rings(person: &Person<'_>) -> Vec<(Pos2, f32)> {
    let read = |shape: &Shape| match shape {
        Shape::Circle(c) if c.fill == Color32::TRANSPARENT => Some((c.center, c.radius)),
        _ => None,
    };
    shapes(person).iter().filter_map(read).collect()
}

/// Dashes along the edge of this outline.
fn dashes(person: &Person<'_>, outline: Object) -> usize {
    let middle = person.on_screen(outline.centre);
    let edge = person.on_screen(outline.centre + Point::new(outline.radius, 0.0));
    let on_edge = |p: &Pos2| (p.distance(middle) - middle.distance(edge)).abs() < 1.0;
    let is_dash = |shape: &&Shape| match shape {
        Shape::LineSegment { points, .. } => points.iter().all(on_edge),
        _ => false,
    };
    shapes(person).iter().filter(is_dash).count()
}

fn is_ringed(person: &Person<'_>, outline: Object) -> bool {
    let middle = person.on_screen(outline.centre);
    let edge = person.on_screen(outline.centre + Point::new(outline.radius, 0.0));
    let reach = middle.distance(edge);
    let is_it =
        |(at, radius): (Pos2, f32)| at.distance(middle) < 0.5 && (radius - reach).abs() < 0.5;
    rings(person).into_iter().any(is_it)
}

fn ask<'a>(size: Vec2, guess: Guess) -> (Person<'a>, Held) {
    let (mut person, held) = person_at(size);
    let at = person.on_screen(HERE);
    move_to(&mut person, at);
    quick_click(&mut person, at);
    held.answer(guess);
    pass(&mut person, 0.6);
    (person, held)
}

#[test]
fn a_rival_is_on_show_too_but_fainter() {
    let (ball, shadow) = (
        object(HERE, 30.0),
        object(HERE + Point::new(70.0, 0.0), 32.0),
    );
    for size in [LAPTOP_AT_200, LAPTOP] {
        let (mut person, held) = ask(size, Guess::Unclear(vec![ball, shadow]));
        assert!(is_ringed(&person, ball) && dashes(&person, ball) == 0);
        assert!(!is_ringed(&person, shadow) && dashes(&person, shadow) > 8);
        assert!(person.sees("Which circle is the object?"), "at {size}");

        // A click there only turns to it.
        let there = person.on_screen(shadow.centre);
        move_to(&mut person, there);
        quick_click(&mut person, there);
        pass(&mut person, 0.6);
        assert!(held.followed().is_empty());
        assert!(is_ringed(&person, shadow) && dashes(&person, ball) > 8);
        assert!(dashes(&person, shadow) == 0);

        // Where there is no rival, there is nothing to choose from.
        let (person, _) = ask(size, Guess::Unclear(vec![ball]));
        assert!(is_ringed(&person, ball) && dashes(&person, shadow) == 0);
        assert!(person.sees("Is this the object?"));
    }
}

/// How many dashes there are to see. Each is made of short lines, one after another, and is
/// drawn twice, the dark one first.
fn separate_dashes(person: &Person<'_>, outline: Object) -> usize {
    let middle = person.on_screen(outline.centre);
    let edge = person.on_screen(outline.centre + Point::new(outline.radius, 0.0));
    let on_edge = |p: &Pos2| (p.distance(middle) - middle.distance(edge)).abs() < 1.0;
    let read = |shape: &Shape| match shape {
        Shape::LineSegment { points, .. } if points.iter().all(on_edge) => Some(*points),
        _ => None,
    };
    let lines: Vec<_> = shapes(person).iter().filter_map(read).collect();
    let goes_on = |from: Pos2| lines.iter().any(|line| line[1].distance(from) < 0.01);
    lines.iter().filter(|line| !goes_on(line[0])).count() / 2
}

/// Two or three dashes are no circle.
#[test]
fn a_very_small_rival_still_looks_like_a_circle() {
    let ball = object(HERE, 30.0);
    for size in [LAPTOP_AT_200, LAPTOP] {
        for radius in [3.0, 5.0, 9.0] {
            let speck = object(HERE + Point::new(60.0, 0.0), radius);
            let (person, _) = ask(size, Guess::Unclear(vec![ball, speck]));
            let count = separate_dashes(&person, speck);
            assert!(count >= 5, "{count} for {radius} at {size}");
        }
    }
}

/// Where these words are, all of them on show and none on the video. They are whole
/// sentences. A title is read out together with its hint, so more may follow it there.
pub fn words_on_show(person: &Person<'_>, size: Vec2, words: &str) -> Rect {
    assert!(words.ends_with(['.', '?']), "{words}");
    let is_it = |node: &AccessKitNode<'_>| {
        let value = node.value().unwrap_or_default();
        let is_read_out = node.live() == Live::Polite;
        let is_title = |rest: &str| is_read_out && rest.starts_with(' ');
        let rest = value.strip_prefix(words);
        node.role() == Role::Label && rest.is_some_and(|rest| rest.is_empty() || is_title(rest))
    };
    let place = person.window.get_by(is_it).rect();
    let window = Rect::from_min_size(Pos2::ZERO, size);
    assert!(window.contains_rect(place), "{words} at {size}: {place}");
    let is_video =
        |node: &AccessKitNode<'_>| node.label().is_some_and(|l| l.starts_with("Video. "));
    let video = person.window.get_by(is_video).rect();
    assert!(place.bottom() <= video.top(), "{words} at {size}: {place}");
    place
}

/// Nor does the video move when the words change.
#[test]
fn a_click_that_finds_nothing_says_so_and_one_drag_is_enough() {
    let how = "Drag from the object's middle to its edge. Or click its middle, then its edge.";
    for size in SIZES {
        let (mut person, held) = person_at(size);
        let at = person.on_screen(HERE);
        move_to(&mut person, at);
        quick_click(&mut person, at);
        assert_eq!(person.on_screen(HERE), at, "looking at {size}");
        held.answer(Guess::Nothing);
        pass(&mut person, 0.6);
        assert_eq!(person.on_screen(HERE), at, "nothing at {size}");
        words_on_show(&person, size, "No clear edge found here.");
        words_on_show(&person, size, how);
        let to = person.on_screen(HERE + Point::new(0.0, 25.0));
        drag(&mut person, at, to);
        assert_drawn(&held, HERE, 25.0);

        // Whoever chose to draw it has not failed to find anything.
        let (mut person, held) = ask(size, Guess::Unclear(vec![object(HERE, 60.0)]));
        person.click("Draw it");
        pass(&mut person, 0.6);
        assert_eq!(person.on_screen(HERE), at, "drawing at {size}");
        words_on_show(&person, size, "Draw a circle round the object.");
        words_on_show(&person, size, how);
        drag(&mut person, at, to);
        assert_drawn(&held, HERE, 25.0);
    }
}

/// Also what to do if it is something else, and all of it at once.
#[test]
fn the_question_says_what_to_do_if_the_circle_is_wrong() {
    let (ball, wall) = (object(HERE, 30.0), object(HERE, 80.0));
    let one = "If so, click in it. If not, drag from the object's middle to its edge.";
    let two = "Click in it. If neither, drag from the object's middle to its edge.";
    let more = "Click in it. If none, drag from the object's middle to its edge.";
    let cases = [
        (vec![ball], one),
        (vec![ball, wall], two),
        (vec![ball, wall, object(HERE, 50.0)], more),
    ];
    for size in SIZES {
        for (all, words) in cases.clone() {
            let (person, _) = ask(size, Guess::Unclear(all));
            let place = words_on_show(&person, size, words);
            assert!(place.height() < 20.0, "{words} at {size}: {place}");
            // It is no use to somebody who cannot drag.
            person.find("Draw it");
        }
    }
}

/// The largest ring there is belongs to the enlarged picture.
fn enlarged(person: &Person<'_>) -> (Pos2, f32) {
    let largest = rings(person).into_iter().max_by(|a, b| a.1.total_cmp(&b.1));
    largest.expect("a ring")
}

/// However small it is, and a click means what is seen under it.
#[test]
fn a_small_circle_is_judged_and_answered_enlarged() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        for radius in [2.0, 4.0, 6.0] {
            let ball = object(HERE, radius);
            let when = format!("{radius} at {size}");
            let (mut person, held) = ask(size, Guess::Unclear(vec![ball]));
            let (middle, reach) = enlarged(&person);
            let at = person.on_screen(HERE);
            assert!(
                reach > 15.0 && middle.distance(at) > 28.0,
                "{when}: {reach}"
            );
            // A drag there would draw something else than it seems to.
            let why = "The enlarged part is only for clicks. To draw a circle, choose Draw it.";
            assert!(!person.sees(why), "{when}");
            drag(&mut person, middle, middle + Vec2::new(15.0, 0.0));
            pass(&mut person, 0.6);
            assert!(person.sees(why), "{when}");
            assert_eq!(person.on_screen(HERE), at, "{when}");
            assert!(held.followed().is_empty(), "{when}");
            assert_eq!(person.session().offered(), Some(ball), "{when}");
            let edge = middle + Vec2::new(0.8 * reach, 0.0);
            move_to(&mut person, edge);
            quick_click(&mut person, edge);
            assert_eq!(held.followed(), [Circle::Found(ball)], "{when}");
            assert_eq!(held.looks().len(), 1, "{when}");
        }
    }
}

/// The circle that lost the object stays enlarged. What is under the enlarged picture is
/// hidden, so nobody means that.
#[test]
fn after_a_loss_a_click_in_the_enlarged_picture_marks_what_is_seen_there() {
    let radius = 4.0;
    for size in [LAPTOP_AT_200, LAPTOP] {
        let (mut person, held) = ask(size, Guess::Unclear(vec![object(HERE, radius)]));
        let at = person.on_screen(HERE);
        quick_click(&mut person, at);
        held.lose();
        pass(&mut person, 0.6);
        assert!(person.session().was_lost_at_once(), "at {size}");
        let (middle, reach) = enlarged(&person);
        assert!(reach > 15.0 && middle.distance(person.on_screen(HERE)) > 28.0);

        drag(&mut person, middle, middle + Vec2::new(15.0, 0.0));
        pass(&mut person, 0.6);
        assert_eq!(held.followed().len(), 1, "a drag at {size}");
        assert!(person.session().was_lost_at_once(), "a drag at {size}");
        assert!(person.session().object().marks.is_empty());

        // No hand is quite still.
        let place = middle + Vec2::new(0.5 * reach, 0.0);
        move_to(&mut person, place);
        button(&mut person, place, true);
        let slipped = place + Vec2::new(4.0, 0.0);
        move_to(&mut person, slipped);
        button(&mut person, slipped, false);
        let marks = &person.session().object().marks;
        let seen = HERE + Point::new(0.5 * radius, 0.0);
        assert!(marks[&0].pixel.distance(seen) < 0.1, "{marks:?} at {size}");
        assert_eq!((marks.len(), person.session().frame()), (1, 1));
        assert_eq!(held.followed().len(), 1);
    }
}

/// A ball in front of a disc, whichever of them the program thinks of first.
fn ball_and_disc() -> (Object, Object, [Vec<Object>; 2]) {
    let ball = object(HERE, 15.0);
    let disc = object(HERE + Point::new(30.0, 0.0), 70.0);
    (ball, disc, [vec![disc, ball], vec![ball, disc]])
}

type Click = fn(&mut Person<'_>, Point);

fn click_there(person: &mut Person<'_>, at: Point) {
    let at = person.on_screen(at);
    move_to(person, at);
    quick_click(person, at);
}

#[test]
fn a_click_on_a_ball_in_front_of_a_disc_asks_about_the_ball() {
    let (ball, disc, orders) = ball_and_disc();
    for size in SIZES {
        let [disc_first, ball_first] = orders.clone();
        let ways: [(Vec<Object>, Click); 4] = [
            (disc_first.clone(), click_there),
            (disc_first, tap),
            (ball_first.clone(), click_there),
            (ball_first, tap),
        ];
        for (all, click) in ways {
            let (mut person, held) = ask(size, Guess::Unclear(all));
            assert!(person.sees("Which circle is the object?"), "at {size}");
            let place = person.on_screen(HERE);
            click(&mut person, HERE);
            pass(&mut person, 0.6);
            assert!(held.followed().is_empty(), "at {size}");
            assert!(is_ringed(&person, ball) && dashes(&person, ball) == 0);
            assert!(!is_ringed(&person, disc) && dashes(&person, disc) > 8);
            // It may have been the full circle before, so the words have to change.
            assert!(!person.sees("Which circle is the object?"), "at {size}");
            assert!(person.sees("Is this the object?"), "at {size}");
            assert!(person.sees("If so, click in it."), "at {size}");
            person.find("Next circle");
            assert_eq!(person.on_screen(HERE), place, "at {size}");
            click(&mut person, HERE);
            assert_eq!(held.followed(), [Circle::Found(ball)], "at {size}");
            assert_eq!(held.looks().len(), 1, "at {size}");
        }
    }
}

#[test]
fn two_quick_clicks_where_circles_overlap_follow_none() {
    let (ball, _, orders) = ball_and_disc();
    for all in orders {
        for click in [click_there, tap] {
            let (mut person, held) = ask(LAPTOP, Guess::Unclear(all.clone()));
            click(&mut person, HERE);
            click(&mut person, HERE);
            pass(&mut person, 0.6);
            assert!(held.followed().is_empty(), "{all:?}");
            assert_eq!(person.session().offered(), Some(ball), "{all:?}");
        }
    }
}

#[test]
fn whoever_means_the_disc_behind_the_ball_gets_the_disc() {
    let (ball, disc, orders) = ball_and_disc();
    let beside = HERE + Point::new(60.0, 0.0);
    let [disc_first, ball_first] = orders;
    // At once where the ball is not.
    let (mut person, held) = ask(LAPTOP, Guess::Unclear(disc_first.clone()));
    click_there(&mut person, beside);
    assert_eq!(held.followed(), [Circle::Found(disc)]);

    let ways: [Click; 2] = [click_there, |person, _| person.click("Next circle")];
    for all in [disc_first, ball_first.clone()] {
        for turn in ways {
            let (mut person, held) = ask(LAPTOP, Guess::Unclear(all.clone()));
            click_there(&mut person, HERE);
            pass(&mut person, 0.6);
            assert_eq!(person.session().offered(), Some(ball));
            turn(&mut person, beside);
            pass(&mut person, 0.6);
            assert!(held.followed().is_empty());
            assert!(is_ringed(&person, disc) && dashes(&person, ball) > 0);
            // Now all of it says yes, also where the ball is.
            click_there(&mut person, HERE);
            assert_eq!(held.followed(), [Circle::Found(disc)]);
        }
    }

    // The cross is on the ball all the time.
    let (mut person, held) = person_at(LAPTOP);
    let there = Point::new(60.0, 20.0);
    let all = ball_first
        .into_iter()
        .map(|o| object(o.centre + there, o.radius));
    let all = Vec::from_iter(all);
    enter_in_the_middle(&mut person, &held, Guess::Unclear(all.clone()));
    key(&mut person, Key::Enter, false);
    person.press(Key::ArrowRight);
    pass(&mut person, 0.6);
    person.press(Key::Enter);
    assert_eq!(held.followed(), [Circle::Found(all[1])]);
}

/// Both are so small that they are shown enlarged.
#[test]
fn circles_that_overlap_are_told_apart_in_the_enlarged_picture_too() {
    let (ball, disc) = (object(HERE, 2.5), object(HERE + Point::new(2.0, 0.0), 6.0));
    for size in [LAPTOP_AT_200, LAPTOP] {
        for all in [[disc, ball], [ball, disc]] {
            let (mut person, held) = ask(size, Guess::Unclear(all.to_vec()));
            let (middle, reach) = enlarged(&person);
            assert!(middle.distance(person.on_screen(HERE)) > 28.0, "at {size}");
            let off = (HERE - all[0].centre) * (f64::from(reach) / all[0].radius);
            let on_ball = middle + Vec2::new(off.x as f32, off.y as f32);
            move_to(&mut person, on_ball);
            quick_click(&mut person, on_ball);
            // It has only just come.
            let (on_ball, _) = enlarged(&person);
            move_to(&mut person, on_ball);
            quick_click(&mut person, on_ball);
            pass(&mut person, 0.6);
            assert!(held.followed().is_empty(), "{all:?} at {size}");
            assert_eq!(person.session().offered(), Some(ball), "{all:?} at {size}");
            quick_click(&mut person, on_ball);
            assert_eq!(held.followed(), [Circle::Found(ball)], "{all:?} at {size}");
            assert_eq!(held.looks().len(), 1, "{all:?} at {size}");
        }
    }
}
