//! Looking through the places near where the object was lost.

use super::*;
use eframe::egui::{Color32, Rect, Shape};
use graph::{graph_rect, shapes};
use stuck::{BALL, START, click_the_ball, person_at_start};

/// Lost after these three, which are to be checked.
const LAST: [usize; 3] = [START + 1, START + 2, START + 3];

fn person_who_lost_it<'a>(size: Vec2) -> Person<'a> {
    let mut person = person_at_start(size, &[Ok(4)]);
    click_the_ball(&mut person);
    assert_eq!(person.session().to_check(), LAST);
    person
}

fn see_picture(person: &mut Person<'_>) {
    person.wait("its picture", |p| p.window.state().is_up_to_date());
}

/// The places still to check, and the frame on show.
fn left(person: &Person<'_>) -> (Vec<usize>, usize) {
    let session = person.session();
    (session.to_check(), session.frame())
}

#[test]
fn one_click_keeps_moves_or_removes_a_place() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_who_lost_it(size);
        assert!(person.sees(
            "Check the last 3 places before this. Some may be wrong, and the uncertainty does not allow for that."
        ));
        person.click("Next place to check");
        see_picture(&mut person);
        assert_eq!(left(&person), (LAST.to_vec(), LAST[0]), "at {size}");
        assert!(person.sees("Is the ring on the middle of the object?"));
        person.click("This is right");
        see_picture(&mut person);
        assert_eq!(left(&person), (LAST[1..].to_vec(), LAST[1]), "at {size}");
        person.click("Move");
        person.click_on_video(BALL);
        see_picture(&mut person);
        assert_eq!(left(&person), (LAST[2..].to_vec(), LAST[2]), "at {size}");
        person.click("Remove");
        assert!(left(&person).0.is_empty(), "at {size}");
        let marks = &person.session().object().marks;
        assert!(marks[&LAST[1]].run.is_none() && !marks.contains_key(&LAST[2]));
        assert!(person.window.query_by_label("All are right").is_none());
    }
}

#[test]
fn a_place_can_be_chosen_from_the_list() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_who_lost_it(size);
        if size == LAPTOP_AT_200 {
            person.click("To check (3)");
        }
        assert!(person.window.query_by_label("To check (3)").is_some());
        let time = person.session().clock(LAST[1]);
        person.click(&format!("Place to check at {time}"));
        assert_eq!(person.session().frame(), LAST[1], "at {size}");
    }
}

#[test]
fn the_keyboard_is_enough_to_check_places() {
    let mut person = person_who_lost_it(LAPTOP);
    person.tab_to("Next place to check");
    person.press(Key::Enter);
    see_picture(&mut person);
    person.tab_to("This is right");
    person.press(Key::Enter);
    assert_eq!(left(&person), (LAST[1..].to_vec(), LAST[1]));
    see_picture(&mut person);
    person.tab_to("All are right");
    person.press(Key::Enter);
    assert!(left(&person).0.is_empty());
}

/// Nobody should have to save anything to learn that a result uses them.
#[test]
fn a_result_comes_with_the_warning_and_a_way_to_the_places() {
    let warning = "The curve uses 3 places that have not been checked.";
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_who_lost_it(size);
        person.click("Finish here");
        assert!(!person.sees(warning), "at {size} there is no curve yet");
        person.click("Straight line");
        assert!(person.sees(warning), "at {size}");
        person.click("Next place to check");
        assert_eq!(person.session().frame(), LAST[0], "at {size}");
        person.click("All are right");
        assert!(!person.sees(warning), "at {size}");
    }
}

/// Hollow triangles in part of the window.
fn signs(person: &Person<'_>, part: Rect) -> usize {
    let is_sign = |shape: &Shape| match shape {
        Shape::Path(path) => {
            let is_hollow = path.closed && path.fill == Color32::TRANSPARENT;
            is_hollow && path.points.len() == 3 && part.contains(path.points[0])
        }
        _ => false,
    };
    shapes(person).iter().filter(|shape| is_sign(shape)).count()
}

#[test]
fn places_to_check_have_a_sign_of_their_own_on_the_video_and_the_graph() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = person_who_lost_it(size);
        let clip = &person.session().clip;
        let corner = Point::new(clip.width as f64, clip.height as f64);
        let video = Rect::from_two_pos(
            person.on_screen(Point::new(0.0, 0.0)),
            person.on_screen(corner),
        );
        // Each is drawn twice on the video, with a light edge, and once on the graph,
        // which has one more in its key.
        let graph = graph_rect(&person);
        assert_eq!((signs(&person, video), signs(&person, graph)), (6, 4));
        let has_key = |shape: &Shape| match shape {
            Shape::Text(text) => text.galley.text() == "To check (3)" && graph.contains(text.pos),
            _ => false,
        };
        assert!(shapes(&person).iter().any(has_key), "at {size}");
        person.window.get_by_label_contains("4 points, 3 to check");

        person.click("All are right");
        let (video, graph) = (signs(&person, video), signs(&person, graph_rect(&person)));
        assert_eq!((video, graph), (0, 0));
        assert!(person.window.query_by_label_contains("to check").is_none());
    }
}

/// Once the user goes on, it keeps what it has without the bar. Before that the video
/// matters more, and the reason for stopping needs room.
#[test]
fn the_graph_stays_large_enough_above_the_bar() {
    let mut person = person_who_lost_it(LAPTOP_AT_200);
    let stopped = 2.0 * person.graph_height();
    person.click("Finish here");
    let finished = 2.0 * person.graph_height();
    person.click("Straight line");
    let curve = 2.0 * person.graph_height();
    let heights = [stopped, finished, curve];
    assert!(
        stopped >= 150.0 && finished >= 250.0 && curve >= 250.0,
        "{heights:?}"
    );
}

/// The bar is about the object that is chosen. What is left to check of the other one
/// must not go out of sight with it.
#[test]
fn each_object_has_its_own_places_to_check() {
    for (size, least) in [(LAPTOP_AT_200, 190.0), (LAPTOP, 250.0)] {
        let mut person = person_at_start(size, &[Ok(4), Ok(4)]);
        click_the_ball(&mut person);
        person.click("Finish here");
        person.click("Add another object");
        click_the_ball(&mut person);
        person.click("Finish here");
        person.click("Straight line");
        let height = LAPTOP.x / size.x * person.graph_height();
        println!("graph of two objects above the bar at {size}: {height}");
        assert!(height >= least, "{height} at {size}");

        person.find("Object B, 3 to check");
        person.click("All are right");
        assert!(left(&person).0.is_empty(), "at {size}");
        person.find("Object B");
        // With the one that explains them.
        assert_eq!(signs(&person, graph_rect(&person)), 4, "at {size}");
        person.click("Object A, 3 to check");
        assert_eq!(left(&person).0, LAST, "at {size}");
        person.click("Next place to check");
        see_picture(&mut person);
        person.click("This is right");
        assert_eq!(left(&person).0, LAST[1..], "at {size}");
        person.find("Object A, 2 to check");
    }
}
