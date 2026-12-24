//! Marking by hand from the first click to the last.

use super::closer::{ball, by_hand, mark};
use super::*;
use eframe::egui::Shape;

/// How many of the marks are drawn on the video.
fn dots(person: &Person<'_>) -> usize {
    let is_dot = |shape: &Shape, at| match shape {
        Shape::Circle(dot) => dot.radius == 2.4 && dot.center.distance(at) < 0.5,
        _ => false,
    };
    let shapes = &person.window.output().shapes;
    let marks = person.session().object().marks.values();
    marks
        .filter(|mark| {
            let at = person.on_screen(mark.pixel);
            shapes.iter().any(|clipped| is_dot(&clipped.shape, at))
        })
        .count()
}

/// They can lie over the object if it moves slowly.
#[test]
fn the_points_so_far_can_be_hidden() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = by_hand(size);
        mark(&mut person, 5);
        assert_eq!(dots(&person), 5);
        person.click("Show points");
        assert_eq!(dots(&person), 0);
        assert_eq!(person.session().object().marks.len(), 5);
        for name in ["Done", "Skip this frame", "Enlarge"] {
            person.find(name);
        }
        // It stays like that from one click to the next.
        mark(&mut person, 1);
        assert_eq!(dots(&person), 0);
        // The one that the arrow keys move has to be seen.
        person.press(Key::ArrowRight);
        ball(&mut person);
        assert_eq!(dots(&person), 1);
        // Nothing is in the way any more.
        person.click("Done");
        assert_eq!(dots(&person), 6);
    }
}

const LAST: &str = "That was the last frame to mark.";

#[test]
fn it_is_said_why_marking_ends() {
    for size in [LAPTOP_AT_200, LAPTOP] {
        for skips in [false, true] {
            let mut person = by_hand(size);
            mark(&mut person, 3);
            assert!(!person.sees(LAST));
            while person.session().aim() == Aim::Object(Tool::Mark) {
                if skips {
                    person.click("Skip this frame");
                } else {
                    mark(&mut person, 1);
                }
            }
            assert!(person.sees(LAST), "at {size}");
            person.click("Back one frame");
            assert!(!person.sees(LAST), "it is another frame");
        }
        let mut person = by_hand(size);
        mark(&mut person, 3);
        person.click("Done");
        assert!(!person.sees(LAST), "it was the student who ended it");
    }
}

/// The fast ball of a clip in full size, on a small screen.
#[test]
fn twenty_points_take_twenty_clicks_and_hardly_any_waiting() {
    const POINTS: usize = 20;
    let folder = new_folder("by hand");
    let mut person = Person::at(LAPTOP_AT_200);
    person.drop_file(&phone::write(&folder));
    person.wait("the clip to open", |p| p.shows_video());
    let foot = Point::new(900.0, 1700.0);
    let top = Point::new(foot.x, foot.y - phone::PIXELS_PER_METRE);
    person.drag_on_video(foot, top);
    person.type_text("1");
    person.press(Key::Enter);
    person.click("Mark by hand");
    let before = person.did.len();
    let mut slowest = Duration::ZERO;
    for _ in 0..POINTS {
        let session = person.session();
        let at = phone::pixel(session.clip.time(session.frame()));
        let start = Instant::now();
        person.click_on_video(at);
        person.wait("the next picture", |p| p.window.state().is_up_to_date());
        slowest = slowest.max(start.elapsed());
    }
    assert_eq!(person.did.len() - before, POINTS);
    assert_eq!(person.session().object().marks.len(), POINTS);
    person.click("Done");
    person.click("Parabola");
    let g = gravity(&person);
    println!("{POINTS} points by hand, {slowest:?} for the slowest, g = {g}");
    assert!((g / demo::G - 1.0).abs() < 0.01, "{g}");
    assert!(slowest < Duration::from_secs(1), "{slowest:?}");
    drop(person);
    once_free(|| std::fs::remove_dir_all(&folder));
}
