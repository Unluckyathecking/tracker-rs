//! A person chooses what to see of each track, and which points have labels.

mod drawn;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use drawn::points;
use eframe::egui::{Key, Modifiers, Rect, Shape, Vec2};
use egui_kittest::kittest::Queryable;
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use tracker_app::model::{Aim, Tool};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Mark, Project, TrackedObject};

fn open_tool(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("trail");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("trails"));
}

/// The sample with its ball followed, every place looked at, and the clip at this frame.
fn checked(size: Vec2, frame: usize) -> Person<'static> {
    let mut first = Person::at(LAPTOP);
    graph_the_sample(&mut first);
    let mut person = open_with(size, &first, |project| {
        let object = &mut project.objects[0];
        object.to_check.clear();
        object.hard_to_follow = false;
    });
    show(&mut person, frame);
    person
}

fn show(person: &mut Person<'_>, frame: usize) {
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().show(frame);
    person.wait("the picture", |p| p.window.state().is_up_to_date());
    person.look();
}

/// Click something in the panel, which may have to be scrolled to.
fn choose(person: &mut Person<'_>, name: &str) {
    person.window.get_by_label(name).scroll_to_me();
    for _ in 0..3 {
        person.look();
    }
    person.click(name);
    person.look();
}

/// The frames that have a point on the video.
fn seen(person: &Person<'_>, object: usize) -> Vec<usize> {
    points(person, object, true)
}

fn marked(person: &Person<'_>) -> Vec<usize> {
    person.session().object().marks.keys().copied().collect()
}

/// The words on the video that are among these.
fn labels(person: &Person<'_>, wanted: &[String]) -> Vec<(String, Rect)> {
    let shapes = &person.window.output().shapes;
    let texts = shapes.iter().filter_map(|shape| match &shape.shape {
        // Only labels are this small.
        Shape::Text(text) if text.galley.job.sections[0].format.font_id.size == 12.0 => {
            Some((text.galley.text().to_owned(), text.visual_bounding_rect()))
        }
        _ => None,
    });
    texts.filter(|(text, _)| wanted.contains(text)).collect()
}

fn numbers(person: &Person<'_>) -> Vec<String> {
    let all = 0..person.session().clip.times.len();
    all.map(|frame| frame.to_string()).collect()
}

/// How many pieces of a line go from point to point, and through how many points.
fn lines(person: &Person<'_>) -> Vec<usize> {
    let marks = &person.session().object().marks;
    let places: Vec<_> = marks.values().map(|m| person.on_screen(m.pixel)).collect();
    let shapes = &person.window.output().shapes;
    let paths = shapes.iter().filter_map(|shape| match &shape.shape {
        Shape::Path(path) if !path.closed && path.stroke.width == 1.0 => Some(&path.points),
        _ => None,
    });
    let of_track = paths.filter(|path| {
        let mut corners = path.iter();
        corners.all(|corner| places.iter().any(|at| at.distance(*corner) < 0.5))
    });
    of_track.map(Vec::len).collect()
}

#[test]
fn nothing_changes_until_something_is_chosen() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let before = person.session().project().clone();
    let all = marked(&person);
    assert_eq!(seen(&person, 0), all);
    assert!(lines(&person).is_empty());
    open_tool(&mut person);
    assert_eq!(seen(&person, 0), all);
    assert!(lines(&person).is_empty());
    // What is chosen already changes nothing.
    choose(&mut person, "The whole track");
    person.press(Key::Escape);
    assert_eq!(person.session().project(), &before);
}

#[test]
fn a_choice_is_seen_at_once_undone_and_left() {
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = checked(size, 25);
        open_tool(&mut person);
        let all = marked(&person);
        let now = person.session().frame();
        let up_to_now: Vec<usize> = all.iter().copied().filter(|n| *n <= now).collect();

        choose(&mut person, "Nothing");
        assert!(seen(&person, 0).is_empty(), "at {size}");
        choose(&mut person, "Only the current point");
        assert_eq!(seen(&person, 0), [now]);
        choose(&mut person, "The last points:");
        let last = &up_to_now[up_to_now.len().saturating_sub(10)..];
        assert_eq!(seen(&person, 0), last);
        choose(&mut person, "All points up to now");
        assert_eq!(seen(&person, 0), up_to_now);

        // Each was a step of its own.
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(seen(&person, 0), last);
        person.press_with(Modifiers::COMMAND, Key::Z);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(seen(&person, 0).is_empty());
        assert_eq!(person.session().aim(), Aim::InHand);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(seen(&person, 0), [now]);

        // It stays when the tool is put away.
        person.press(Key::Escape);
        assert_eq!(person.session().aim(), Aim::Nothing);
        assert_eq!(seen(&person, 0), [now]);
        open_tool(&mut person);
        choose(&mut person, "Usual look");
        assert_eq!(seen(&person, 0), all);
        assert!(person.session().project().tools.is_empty());
    }
}

/// No mouse at all, in the smallest window.
#[test]
fn everything_can_be_chosen_with_the_keyboard() {
    let mut person = checked(SMALLEST, 25);
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("trails");
    person.press(Key::Enter);
    person.tab_to("How many points");
    person.type_text("4");
    person.press(Key::Enter);
    person.look();
    assert_eq!(seen(&person, 0).len(), 4);
    person.tab_to("Join the points by a line");
    person.press(Key::Space);
    person.look();
    assert_eq!(lines(&person), [4]);
    person.tab_to("Frame number");
    person.press(Key::Space);
    person.look();
    assert!(!labels(&person, &numbers(&person)).is_empty());
    person.press(Key::Escape);
    assert_eq!(person.session().in_hand(), None);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(labels(&person, &numbers(&person)).is_empty());
    assert_eq!(lines(&person), [4]);
}

/// Someone who opens the project of the first after this has changed it.
fn open_with(size: Vec2, first: &Person<'_>, change: impl FnOnce(&mut Project)) -> Person<'static> {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let name = format!("tracker-trails-{}-{count}.motion", std::process::id());
    let file = std::env::temp_dir().join(name);
    let mut project = first.session().project().clone();
    change(&mut project);
    std::fs::write(&file, project.to_bytes().unwrap()).unwrap();
    let mut person = Person::at(size);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    std::fs::remove_file(&file).unwrap();
    assert_eq!(person.session().project(), &project);
    person
}

/// Every place of the sample but the first is to check, as the ball is fast for its size.
#[test]
fn places_to_check_are_told_whatever_is_chosen() {
    for size in [SMALLEST, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        let count = person.session().to_check().len();
        assert!(count > 50);
        let told = format!("{count} to check");
        show(&mut person, 25);
        open_tool(&mut person);
        person.find(&format!(
            "{count} places are still to be checked. They are the hollow triangles."
        ));
        assert!(!says(&person, &told));
        for (choice, points) in [
            // The one on show can still be judged.
            ("Nothing", 25..=25),
            ("Only the current point", 25..=25),
            ("The last points:", 16..=25),
            ("All points up to now", 1..=25),
        ] {
            choose(&mut person, choice);
            assert!(says(&person, &told), "{choice}");
            let hollow: Vec<usize> = points.collect();
            let seen = seen(&person, 0);
            assert_eq!(seen[seen.len() - hollow.len()..], hollow, "{choice}");
        }
        choose(&mut person, "The whole track");
        assert!(!says(&person, &told));
        choose(&mut person, "Nothing");
        // It stays when the tool is put away, and while marking.
        person.press(Key::Escape);
        assert!(says(&person, &told));
        let desk = &mut person.window.state_mut().desk;
        desk.session_mut().unwrap().use_tool(Some(Tool::Mark));
        person.look();
        assert!(says(&person, &told));
    }
}

/// The plate that these words stand on.
fn plate(person: &Person<'_>, words: &str) -> Rect {
    let shapes = &person.window.output().shapes;
    let mut places = shapes.iter().filter_map(|shape| match &shape.shape {
        Shape::Text(text) if text.galley.text() == words => Some(text.visual_bounding_rect()),
        _ => None,
    });
    let words = places.next().expect("it is drawn");
    words.expand2(Vec2::new(4.0, 2.0))
}

#[test]
fn what_is_to_check_is_told_where_no_points_or_labels_are() {
    for size in [SMALLEST, LAPTOP] {
        let mut first = Person::at(LAPTOP);
        graph_the_sample(&mut first);
        let mut person = open_with(size, &first, |project| {
            let marks = project.objects[0].marks.clone();
            // By hand, so that they can have labels. They fill the corner at the bottom left.
            let mut dots = TrackedObject::new("Dots");
            for (n, (frame, mark)) in marks.iter().enumerate() {
                let at = Point::new(10.0 + 5.0 * n as f64, 465.0);
                dots.marks.insert(*frame, Mark::by_hand(mark.time, at, 5.0));
            }
            project.objects.push(dots);
        });
        let count = person.session().project().to_check(0).len();
        show(&mut person, 40);
        open_tool(&mut person);
        choose(&mut person, "All points up to now");
        choose(&mut person, "Frame number");
        choose(&mut person, "Same for every object");
        let name = person.session().project().objects[0].name.clone();
        let told = plate(&person, &format!("{name}: {count} to check"));
        for object in &person.session().project().objects {
            for mark in object.marks.values() {
                assert!(!told.contains(person.on_screen(mark.pixel)), "at {size}");
            }
        }
        let labels = labels(&person, &numbers(&person));
        assert!(!labels.is_empty());
        assert!(
            !labels.iter().any(|(_, rect)| rect.intersects(told)),
            "at {size}"
        );
        // It stays there while the clip goes on.
        show(&mut person, 50);
        assert_eq!(plate(&person, &format!("{name}: {count} to check")), told);
    }
}

/// Whether these words are drawn on the video.
fn says(person: &Person<'_>, words: &str) -> bool {
    let shapes = &person.window.output().shapes;
    shapes.iter().any(|shape| match &shape.shape {
        Shape::Text(text) => text.galley.text() == words,
        _ => false,
    })
}

#[test]
fn a_line_is_broken_where_the_object_was_not_found() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let count = marked(&person).len();
    let mut person = open_with(LAPTOP, &person, |project| {
        let object = &mut project.objects[0];
        for frame in [10, 11] {
            object.marks.remove(&frame).unwrap();
            object.missed.insert(frame);
        }
    });
    open_tool(&mut person);
    choose(&mut person, "Join the points by a line");
    assert_eq!(lines(&person), [10, count - 12]);
}

#[test]
fn labels_lie_apart_and_it_is_said_that_some_are_left_out() {
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        open_tool(&mut person);
        let all = marked(&person).len();
        for name in ["Frame number", "Time"] {
            choose(&mut person, name);
            let session = person.session();
            let wanted: Vec<String> = match name {
                "Time" => (0..all).map(|frame| session.clock(frame)).collect(),
                _ => numbers(&person),
            };
            let shown = labels(&person, &wanted);
            let count = shown.len();
            assert!(count >= 3, "{count} at {size}");
            for (n, (text, rect)) in shown.iter().enumerate() {
                let meets = |(_, other): &(String, Rect)| other.intersects(*rect);
                assert!(!shown[..n].iter().any(meets), "{text} at {size}");
            }
            if count < all {
                person.find(&format!(
                    "{count} of {all} labels are shown. More would overlap."
                ));
            }
        }
    }
}

/// They would lie on what has to be clicked.
#[test]
fn labels_go_while_a_click_means_something() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    open_tool(&mut person);
    choose(&mut person, "Frame number");
    choose(&mut person, "Nothing");
    choose(&mut person, "The whole track");
    person.press(Key::Escape);
    let wanted = numbers(&person);
    assert!(!labels(&person, &wanted).is_empty());
    let use_tool = |person: &mut Person<'_>, tool| {
        let desk = &mut person.window.state_mut().desk;
        desk.session_mut().unwrap().use_tool(tool);
        person.look();
    };
    use_tool(&mut person, Some(Tool::Mark));
    assert!(labels(&person, &wanted).is_empty());
    use_tool(&mut person, None);
    assert!(!labels(&person, &wanted).is_empty());
    person.click("Tools");
    person.type_text("tape");
    person.press(Key::Enter);
    assert!(labels(&person, &wanted).is_empty());
    person.press(Key::Escape);
    assert!(!labels(&person, &wanted).is_empty());
}

#[test]
fn marking_by_hand_shows_what_a_click_did() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    open_tool(&mut person);
    choose(&mut person, "Nothing");
    person.press(Key::Escape);
    let desk = &mut person.window.state_mut().desk;
    let session = desk.session_mut().unwrap();
    session.show(5);
    session.use_tool(Some(Tool::Mark));
    person.wait("the frame", |p| p.window.state().is_up_to_date());
    let at = Point::new(300.0, 60.0);
    person.click_on_video(at);
    person.look();
    assert!(person.session().object().marks[&5].pixel.distance(at) < 1.0);
    assert!(seen(&person, 0).contains(&5), "{:?}", seen(&person, 0));
}

#[test]
fn each_object_has_its_own_choice() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let mut person = open_with(LAPTOP, &person, |project| {
        project.objects[0].to_check.clear();
        project.objects[0].hard_to_follow = false;
        let mut cart = TrackedObject::new("Cart");
        for (frame, mark) in &project.objects[0].marks {
            let pixel = mark.pixel + Point::new(0.0, 30.0);
            let mark = Mark::by_hand(mark.time, pixel, 5.0);
            cart.marks.insert(*frame, mark);
        }
        project.objects.push(cart);
    });
    let all = marked(&person);
    open_tool(&mut person);
    choose(&mut person, "Nothing");
    assert_eq!((seen(&person, 0), seen(&person, 1)), (vec![], all.clone()));
    // The tool stays while the panel turns to another object.
    person.click("Object whose track it is");
    person.look();
    person.click("Cart");
    person.look();
    choose(&mut person, "Only the current point");
    let now = person.session().frame();
    assert_eq!((seen(&person, 0), seen(&person, 1)), (vec![], vec![now]));
    choose(&mut person, "Same for every object");
    assert_eq!((seen(&person, 0), seen(&person, 1)), (vec![now], vec![now]));
    assert_eq!(person.session().in_hand(), Some("trails"));
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!((seen(&person, 0), seen(&person, 1)), (vec![], vec![now]));
}

#[test]
fn the_choice_is_saved_with_the_project() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    open_tool(&mut person);
    choose(&mut person, "All points up to now");
    choose(&mut person, "Join the points by a line");
    let kept = person.session().project().tools.clone();
    assert_eq!(kept.len(), 1);
    let mut person = open_with(LAPTOP, &person, |_| {});
    assert_eq!(person.session().project().tools, kept);
    show(&mut person, 12);
    assert_eq!(seen(&person, 0), (0..=12).collect::<Vec<_>>());
}

/// A file may come from anybody.
#[test]
fn damaged_numbers_leave_the_usual_look() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    open_tool(&mut person);
    choose(&mut person, "Nothing");
    let bytes = person.session().project().to_bytes().unwrap();
    let text = String::from_utf8(bytes).unwrap();
    let broken = text.replace("\"last\": 10", "\"last\": 0");
    let broken = broken.replace("\"last\":10", "\"last\":0");
    assert_ne!(broken, text);
    let broken = Project::from_bytes(broken.as_bytes()).unwrap();
    let mut person = open_with(LAPTOP, &person, |project| *project = broken);
    assert_eq!(seen(&person, 0), marked(&person));
    person.click("Tools");
    // Only this tool has all of it, or Enter would take the next one that can be used.
    person.type_text("trails and labels");
    assert!(person.sees("makes no sense, so they look as usual."));
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), None);
}

#[test]
fn the_word_lab_still_leads_to_the_practicals() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    person.click("Tools");
    person.type_text("lab");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("guide"));
}

/// How long it takes to draw the window, with thousands of points in the clip.
#[test]
fn thousands_of_points_do_not_hold_the_window_up() {
    const MANY: usize = 2500;
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let draw = |person: &mut Person<'_>| -> Duration {
        let start = Instant::now();
        for _ in 0..10 {
            person.look();
        }
        start.elapsed() / 10
    };
    let objects = 50;
    let frames = person.session().object().marks.len();
    let mut person = open_with(LAPTOP, &person, |project| {
        // The clip is short, so as many objects as are shown stand for a long one.
        let ball = project.objects[0].clone();
        for n in 1..objects {
            let mut other = ball.clone();
            other.name = format!("Ball {n}");
            for mark in other.marks.values_mut() {
                mark.pixel = mark.pixel + Point::new(0.0, n as f64 * 2.0);
                mark.cov = Cov2::round(0.1);
            }
            project.objects.push(other);
        }
    });
    assert!(objects * frames >= MANY);
    let usual = draw(&mut person);
    open_tool(&mut person);
    choose(&mut person, "Frame number");
    choose(&mut person, "Join the points by a line");
    choose(&mut person, "Same for every object");
    let in_hand = draw(&mut person);
    // With the graph beside it, as before.
    person.press(Key::Escape);
    let with = draw(&mut person);
    assert!(
        in_hand < 4 * usual + Duration::from_millis(50),
        "{in_hand:?}"
    );
    person::tell(&format!("TRAILS usual {usual:?}, with labels {with:?}"));
    assert!(
        with < 4 * usual + Duration::from_millis(50),
        "{with:?} {usual:?}"
    );
}

#[test]
fn everything_fits_in_the_panel() {
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        graph_the_sample(&mut person);
        open_tool(&mut person);
        let window = Rect::from_min_size(Default::default(), size);
        for name in ["Nothing", "The whole track", "How many points", "Done"] {
            let rect = person.window.get_by_label(name).rect();
            assert!(
                rect.left() >= 0.0 && rect.right() <= window.right(),
                "{name}"
            );
        }
    }
}
