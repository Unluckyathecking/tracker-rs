//! While marking by hand the picture is enlarged around the last point, so that a
//! small object that moves fast is easy to hit.

use super::*;
use eframe::egui::Rect;

/// Ready to mark the ball of the sample.
pub fn by_hand(size: Vec2) -> Person<'static> {
    let mut person = Person::at(size);
    open_sample(&mut person);
    person.click("Skip");
    person.click("Mark by hand");
    person
}

/// Where the ball is in the picture asked for, once that is on show.
pub fn ball(person: &mut Person<'_>) -> Point {
    person.wait("the picture", |p| p.window.state().is_up_to_date());
    let session = person.session();
    demo::pixel(session.clip.time(session.frame()))
}

pub fn mark(person: &mut Person<'_>, times: usize) {
    for _ in 0..times {
        let at = ball(person);
        person.click_on_video(at);
    }
    ball(person);
}

/// Points on the screen for each pixel of the video.
fn scale(person: &Person<'_>) -> f32 {
    let along = |x| person.on_screen(Point::new(x, 0.0)).x;
    (along(100.0) - along(0.0)) / 100.0
}

fn graph(person: &Person<'_>) -> Rect {
    let plot = person.window.get_by(|node| {
        let label = node.label();
        label.is_some_and(|label| label.starts_with("Graph of"))
    });
    plot.rect()
}

#[test]
fn the_next_place_of_a_fast_ball_always_shows_enlarged() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = by_hand(size);
        mark(&mut person, 1);
        // One point does not tell how far the ball goes.
        let whole = scale(&person);
        mark(&mut person, 1);
        let mut clicks = 2;
        while person.session().aim() == Aim::Object(Tool::Mark) {
            let at = ball(&mut person);
            let (all, on) = (person.canvas(), person.on_screen(at));
            assert!(all.shrink(10.0).contains(on), "{on:?} in {all:?}");
            let times = scale(&person) / whole;
            assert!(times > 1.9, "{times} times after {clicks} at {size}");
            person.click_on_video(at);
            clicks += 1;
        }
        // Each click counted, and exactly where the ball was.
        let marks = &person.session().object().marks;
        assert_eq!(marks.len(), clicks);
        for mark in marks.values() {
            let off = mark.pixel.distance(demo::pixel(mark.time));
            assert!(off < 0.05, "{off}");
        }
        assert!((scale(&person) - whole).abs() < 0.2 * whole);
    }
}

/// The rest of the enlarged picture reaches under the graph.
#[test]
fn a_click_beside_the_enlarged_picture_puts_no_point() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = by_hand(size);
        mark(&mut person, 4);
        let frame = person.session().frame();
        let graph = graph(&person);
        let at = pos2(graph.left() + 4.0, graph.bottom() - 4.0);
        let edge = person.on_screen(Point::new(640.0, 0.0));
        assert!(edge.x > at.x, "{edge:?} {at:?}");
        person.click_at(at);
        let marks = &person.session().object().marks;
        assert_eq!(marks.len(), 4);
        assert!(!marks.contains_key(&frame));
    }
}

/// It would otherwise run away from the pointer.
#[test]
fn the_picture_stays_where_it_is_while_its_point_is_moved() {
    let mut person = by_hand(LAPTOP);
    mark(&mut person, 4);
    person.press(Key::ArrowRight);
    ball(&mut person);
    let frame = person.session().frame();
    let (mark, place) = (
        |p: &Person<'_>| p.session().object().marks[&frame].pixel,
        |p: &Person<'_>| p.on_screen(Point::new(100.0, 100.0)),
    );
    let (before, there) = (mark(&person), place(&person));
    for _ in 0..3 {
        person.press_with(Modifiers::SHIFT, Key::ArrowRight);
    }
    assert!((mark(&person) - before).distance(Point::new(30.0, 0.0)) < 1e-6);
    assert_eq!(place(&person), there);
}

#[test]
fn undo_goes_back_to_the_picture_of_the_point() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = by_hand(size);
        mark(&mut person, 5);
        let at = ball(&mut person);
        let (frame, there) = (person.session().frame(), person.on_screen(at));
        person.click_on_video(at);
        ball(&mut person);
        assert_ne!(person.session().frame(), frame);
        person.press_with(Modifiers::COMMAND, Key::Z);
        ball(&mut person);
        assert_eq!(person.session().frame(), frame);
        assert_eq!(person.session().aim(), Aim::Object(Tool::Mark));
        assert!(person.on_screen(at).distance(there) < 0.5);
        person.click_on_video(at);
        assert_eq!(person.session().object().marks.len(), 6);
    }
}

#[test]
fn the_whole_picture_can_be_had_back() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = by_hand(size);
        mark(&mut person, 1);
        let whole = scale(&person);
        mark(&mut person, 2);
        assert!(scale(&person) > 1.9 * whole);
        person.click("Enlarge");
        assert!((scale(&person) - whole).abs() < 1e-3);
        // It stays like that until it is wanted again.
        mark(&mut person, 1);
        assert!((scale(&person) - whole).abs() < 1e-3);
        person.click("Enlarge");
        assert!(scale(&person) > 1.9 * whole);
        for name in ["Done", "Skip this frame"] {
            person.find(name);
        }
    }
}

/// Enter must not mark what nobody can see.
#[test]
fn the_cross_of_the_keyboard_stays_in_the_part_that_shows() {
    let mut person = by_hand(LAPTOP);
    mark(&mut person, 8);
    person.tab_to("Video. ");
    let first = |person: &Person<'_>| {
        let from = person.on_screen(Point::default());
        f64::from((person.canvas().left() - from.x) / scale(person))
    };
    let edge = first(&person);
    assert!(edge > 5.0, "{edge}");
    for _ in 0..40 {
        person.press_with(Modifiers::SHIFT, Key::ArrowLeft);
    }
    let frame = person.session().frame();
    person.press(Key::Enter);
    let at = person.session().object().marks[&frame].pixel;
    assert!((at.x - edge).abs() < 0.1, "{at:?} at {edge}");
}

#[test]
fn a_point_is_moved_in_an_enlarged_picture() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        person.wait("the picture", |p| p.window.state().is_up_to_date());
        let whole = scale(&person);
        person.click("Move point");
        let at = ball(&mut person);
        assert!(scale(&person) > 1.9 * whole);
        assert!(person.canvas().contains(person.on_screen(at)));
        person.click("Done");
        assert!((scale(&person) - whole).abs() < 0.2 * whole);
    }
}

/// It has not moved so far, so the picture is enlarged where it no longer is.
#[test]
fn an_object_that_jumps_out_of_the_enlarged_picture_is_found_again() {
    let (rest, away) = (Point::new(100.0, 100.0), Point::new(600.0, 440.0));
    for size in [LAPTOP_AT_200, LAPTOP] {
        for skips in [true, false] {
            let mut person = by_hand(size);
            for _ in 0..4 {
                person.click_on_video(rest);
            }
            ball(&mut person);
            let shows = |p: &Person<'_>| p.canvas().contains(p.on_screen(away));
            assert!(!shows(&person), "it is out of sight at {size}");
            let (jump, before) = (person.session().frame(), person.did.len());
            // The button for a frame where the object cannot be seen, or the one that
            // turns enlarging off.
            person.click(if skips { "Skip this frame" } else { "Enlarge" });
            ball(&mut person);
            assert!(shows(&person), "the whole picture shows at {size}");
            let frame = person.session().frame();
            assert_eq!(frame == jump, !skips);
            person.click_on_video(away);
            assert_eq!(person.did.len() - before, 2, "{:#?}", person.did);
            assert!(person.session().object().marks.contains_key(&frame));
            // The next picture has to show the place that it may have gone to.
            ball(&mut person);
            assert!(shows(&person), "it is followed at {size}");
            if skips {
                // The frame left out can still be marked.
                for _ in frame..person.session().frame() {
                    person.click("Back one frame");
                }
                for _ in jump..frame {
                    person.click("Back one frame");
                }
                ball(&mut person);
                assert_eq!(person.session().frame(), jump);
                assert!(shows(&person), "gone back to at {size}");
                person.click_on_video(away);
                assert!(person.session().object().marks.contains_key(&jump));
            }
        }
    }
}
