//! A person with two balls in one clip.

mod balls;
mod drawn;
#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use calamine::{Reader, Xlsx, open_workbook};
use eframe::egui::{Event, Key, Modifiers, Popup, pos2, vec2};
use egui_kittest::kittest::Queryable;
use person::{LAPTOP, LAPTOP_AT_200, Person};
use tempfile::tempdir;
use tracker_app::model::{Aim, Step, Tool};
use tracker_core::geom::Point;

const FRAMES: usize = 40;
const PIXELS_PER_METRE: f64 = 300.0;

/// They roll towards each other, one above the other.
fn places(t: f64) -> [Point; 2] {
    [
        Point::new(120.0 + 330.0 * t, 200.0),
        Point::new(500.0 - 210.0 * t, 330.0),
    ]
}

/// The first row of a workbook, once all of it is there.
fn headings(book: &std::path::Path) -> Option<Vec<String>> {
    let mut book: Xlsx<_> = open_workbook(book).ok()?;
    let data = book.worksheet_range("Data").ok()?;
    let first = data.rows().next()?;
    Some(first.iter().map(ToString::to_string).collect())
}

/// Open the clip and follow the first ball to its graph.
fn follow_one(person: &mut Person<'_>, clip: &std::path::Path) {
    person.drop_file(clip);
    person.wait("the clip to open", |p| p.shows_video());
    person.drag_on_video(Point::new(100.0, 420.0), Point::new(400.0, 420.0));
    person.type_text("1");
    person.press(Key::Enter);
    person.click_the_circle_at(places(0.0)[0]);
    person.wait("tracking to end", |p| p.is_tracked());
}

fn follow_both(person: &mut Person<'_>, clip: &std::path::Path) {
    follow_one(person, clip);
    person.click("Add another object");
    assert_eq!(person.session().step(), Step::Object);
    person.click_the_circle_at(places(0.0)[1]);
    person.wait("tracking to end", |p| p.is_tracked());
}

fn names(person: &Person<'_>) -> Vec<String> {
    let objects = person.session().objects().iter();
    objects.map(|object| object.name.clone()).collect()
}

/// Each was followed all the way, and not onto the other.
fn assert_both_are_right(person: &Person<'_>) {
    for (which, object) in person.session().project().objects.iter().enumerate() {
        assert_eq!(object.marks.len(), FRAMES, "{}", object.name);
        for (frame, mark) in &object.marks {
            let real = places(*frame as f64 / 60.0)[which];
            let off = mark.pixel.distance(real);
            assert!(off < 1.0, "{} in frame {frame}: {off}", object.name);
        }
    }
}

#[test]
fn a_second_object_takes_two_clicks() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        follow_one(&mut person, &clip);
        assert!(person.did.len() <= 6, "{:#?}", person.did);
        let before = person.did.len();
        person.click("Add another object");
        assert!(person.sees("Click Object B"), "says which to click");
        let has_asked = person.click_the_circle_at(places(0.0)[1]);
        person.wait("tracking to end", |p| p.is_tracked());
        person.tell_actions("two objects to graph", has_asked);
        assert_eq!(person.did.len(), before + 2 + usize::from(has_asked));

        assert_eq!(names(&person), ["Object A", "Object B"]);
        assert_both_are_right(&person);
        assert_eq!(person.session().other_dots()[0].1.len(), FRAMES);
        let session = person.session();
        let speed = |k: usize| session.graph().dots[k].value;
        let gone = (speed(FRAMES - 1) - speed(0)).abs();
        let real = 210.0 / PIXELS_PER_METRE * (FRAMES - 1) as f64 / 60.0;
        assert!((gone - real).abs() < 0.01, "{gone} {real}");
        // The names must not push the graph away. As a pixel on the screen of the laptop.
        for curve in [None, Some("Straight line")] {
            curve.into_iter().for_each(|curve| person.click(curve));
            let height = LAPTOP.x / size.x * person.graph_height();
            println!("graph of two objects at {size} with {curve:?}: {height}");
            assert!(height >= 250.0, "{height} at {size} with {curve:?}");
        }
    }
}

/// The row of names must not close what was open with one object.
#[test]
fn a_second_object_leaves_the_explanations_open() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    let mut person = Person::at(LAPTOP);
    follow_one(&mut person, &clip);
    let is_open = |person: &mut Person<'_>, height: f32| {
        person.window.set_size(vec2(LAPTOP.x, height));
        person.look();
        person.sees("± allows for small errors")
    };
    let mut height = LAPTOP.y;
    while is_open(&mut person, height - 8.0) {
        height -= 8.0;
    }
    // Just tall enough for one, but for what rounding does to a row.
    let height = height + 4.0;
    assert!(
        is_open(&mut person, height) && height < LAPTOP.y,
        "{height}"
    );
    let rest = "Repeat the experiment.";
    assert!(person.sees(rest));
    person.click("Add another object");
    person.click_the_circle_at(places(0.0)[1]);
    person.wait("tracking to end", |p| p.is_tracked());
    assert!(is_open(&mut person, height), "{height}");

    // Nor may they take the height of that row from the graph. It needs 310 with the
    // space around it.
    person.click("Straight line");
    assert!(is_open(&mut person, 840.0));
    let graph = person.graph_height();
    println!("graph of two objects with explanations: {graph}");
    assert!(graph >= 295.0, "{graph}");
    // All that ± means takes two more rows, so it waits until somebody asks.
    assert!(!person.sees(rest));
    person.click("More detail");
    assert!(person.sees(rest));
}

#[test]
fn objects_are_chosen_named_hidden_and_removed() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        follow_both(&mut person, &clip);
        let chosen = |p: &Person<'_>| p.session().chosen_object().place;
        person.click("Object A");
        assert_eq!(chosen(&person), 0);
        // Any of its points on the video will do.
        person.click_on_video(places(0.25)[1]);
        assert_eq!(chosen(&person), 1);

        person.click("Change Object A");
        person.click("Name");
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("Object B");
        assert!(person.sees("Another object has this name."));
        assert_eq!(names(&person), ["Object A", "Object B"]);
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("Trolley");
        assert_eq!(names(&person), ["Trolley", "Object B"]);
        person.click("Green triangle");
        assert_eq!(person.session().objects()[0].look, 2);
        person.click("Hide it");
        assert!(person.session().other_dots().is_empty());
        person.click("Change Trolley");
        person.click("Show it again");
        assert_eq!(person.session().other_dots().len(), 1);

        // The other button on the name opens the same menu.
        person.window.get_by_label("Trolley").click_secondary();
        person.look();
        person.click("Start this object again");
        assert_eq!(person.session().step(), Step::Object);
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().object().marks.len(), FRAMES);

        person.click("Change Trolley");
        person.click("Remove object");
        assert_eq!(names(&person), ["Object B"]);
        assert_eq!(person.session().chosen_object().look, 1);
        assert_eq!(person.session().object().marks.len(), FRAMES);
        let moved =
            "Object B is now measured from its own first point, because you removed Trolley.";
        assert!(person.sees(moved), "at {size}");
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(!person.sees(moved), "at {size}");
        assert!(person.sees("Object B is now measured from the first point of Trolley."));
        assert_eq!(names(&person), ["Trolley", "Object B"]);
        assert_both_are_right(&person);
    }
}

/// It ends the typing, and is no yes to the circle that was on show before.
#[test]
fn enter_after_a_name_begins_no_tracking() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    let mut person = Person::at(LAPTOP);
    follow_both(&mut person, &clip);
    person.click("It went wrong here");
    let points = person.session().object().marks.len();
    person.click_on_video(places((FRAMES - 1) as f64 / 60.0)[1]);
    person.wait("a question", |p| p.session().is_asking());
    assert!(person.session().offered().is_some());

    person.click("Change Object B");
    person.click("Name");
    person.press_with(Modifiers::COMMAND, Key::A);
    person.type_text("Trolley");
    person.press(Key::Enter);
    let session = person.session();
    assert!(session.is_asking() && session.is_settled());
    assert_eq!(session.object().marks.len(), points);
    assert!(person.sees(" Trolley?"), "asks about it by its name");
}

/// Clicking the other object's points on the graph chooses it, unless the next click is
/// for something else. That one would land on the wrong object.
#[test]
fn a_click_on_the_graph_chooses_the_object_there() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    let mut person = Person::at(LAPTOP);
    follow_both(&mut person, &clip);
    let graph = person.window.get_by(|node| {
        let name = node.label().unwrap_or_default();
        name.starts_with("Graph of") && name.ends_with(" of Object B")
    });
    let rect = graph.rect();
    // Object A goes up from the lowest value of all, in the lower left corner.
    let near = (0..40).flat_map(|x| (0..60).map(move |y| (x, y)));
    let mut near = near.map(|(x, y)| {
        pos2(
            rect.left() + 4.0 * x as f32 + 2.0,
            rect.bottom() - 4.0 * y as f32 - 2.0,
        )
    });
    let found = near.find(|at| {
        person.click_at(*at);
        person.session().chosen_object().place == 0
    });
    let at = found.expect("a point of Object A can be clicked");

    person.click("Object B");
    for (button, hint) in [
        (
            "Delete point",
            "Delete the point of Object B in this frame.",
        ),
        (
            "Move point",
            "Put the point of Object B in this frame yourself.",
        ),
    ] {
        let at = person.find(button);
        person.window.event(Event::PointerMoved(at));
        person.look();
        person.look();
        assert!(person.sees(hint), "{hint}");
    }
    person.click("Move point");
    assert!(person.sees("Object B has its point in this frame."));
    person.click_at(at);
    assert_eq!(person.session().chosen_object().place, 1);
    person.click("Done");
    person.click_at(at);
    assert_eq!(person.session().chosen_object().place, 0);
}

#[test]
fn both_objects_are_undone_saved_and_opened_again() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    let file = folder.path().join("balls.motion");
    let mut person = Person::at(LAPTOP);
    follow_both(&mut person, &clip);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().step(), Step::Object);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(names(&person), ["Object"]);
    assert_eq!(person.session().step(), Step::Graph);
    person.press_with(Modifiers::COMMAND, Key::Y);
    person.press_with(Modifiers::COMMAND, Key::Y);
    assert_both_are_right(&person);

    person.press_with(Modifiers::COMMAND, Key::S);
    let question = person.question();
    person.answer(question, &file);
    person.wait("saving", |p| !p.session().is_unsaved());
    let table = folder.path().join("balls.csv");
    person.click("Menu");
    person.click("Save table for a spreadsheet…");
    let question = person.question();
    person.answer(question, &table);
    person.wait("the table", |_| table.is_file());
    person.wait("all of the table", |_| {
        std::fs::read_to_string(&table).is_ok_and(|text| text.lines().count() > FRAMES)
    });
    let text = std::fs::read_to_string(&table).unwrap();
    for heading in ["x (Object A) / m", "x (Object B) / m"] {
        assert!(text.contains(heading), "{heading}");
    }
    let book = folder.path().join("balls.xlsx");
    person.click("Menu");
    person.click("Save table as");
    person.click("Excel workbook…");
    let question = person.question();
    person.answer(question, &book);
    person.wait("the workbook", |_| headings(&book).is_some());
    let headings = headings(&book).unwrap();
    for heading in ["x (Object A) / m", "x (Object B) / m"] {
        assert!(headings.contains(&heading.to_owned()), "{headings:?}");
    }

    let project = person.session().project().clone();
    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().project(), &project);
    person.find("Object A");
    person.find("Object B");
}

/// The menu is for the whole graph and table, and not only for the object that is chosen.
#[test]
fn another_unit_is_for_both_objects() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        follow_both(&mut person, &clip);
        let last = |person: &Person<'_>| {
            let session = person.session();
            let others = session.other_dots();
            [&session.graph().dots, &others[0].1].map(|dots| dots[FRAMES - 1].value)
        };
        let before = last(&person);
        person.click("Unit of the graph");
        person.click("mm");
        let after = last(&person);
        for (one, more) in before.iter().zip(after) {
            assert!((more / one / 1000.0 - 1.0).abs() < 1e-6, "{one} {more}");
        }

        let table = folder.path().join(format!("balls-{}.csv", size.x));
        let desk = &mut person.window.state_mut().desk;
        desk.save_table_to(table.clone());
        person.wait("all of the table", |_| {
            std::fs::read_to_string(&table).is_ok_and(|text| text.lines().count() > FRAMES)
        });
        let text = std::fs::read_to_string(&table).unwrap();
        let heading = text.lines().next().unwrap();
        for wanted in ["x (Object A) / mm", "x (Object B) / mm"] {
            assert!(heading.contains(wanted), "{heading}");
        }
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(last(&person), before);
    }
}

/// No mouse at all, from the first graph on.
#[test]
fn objects_can_be_chosen_and_changed_with_the_keyboard() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    let mut person = Person::at(LAPTOP_AT_200);
    follow_both(&mut person, &clip);
    person.tab_to("Object A");
    person.press(Key::Enter);
    assert_eq!(person.session().chosen_object().place, 0);
    person.tab_to("Change Object B");
    person.press(Key::Enter);
    person.tab_to("Remove object");
    person.press(Key::Enter);
    assert_eq!(names(&person), ["Object A"]);
    person.tab_to("Add another object");
    person.press(Key::Enter);
    assert_eq!(person.session().step(), Step::Object);
}

fn choose_here(person: &mut Person<'_>, frame: usize, name: &str) {
    let tape = person.window.get_by_label("Frame").rect();
    let part = frame as f32 / (FRAMES - 1) as f32;
    let x = tape.left() + 8.0 + part * (tape.width() - 16.0);
    person.click_at(pos2(x, tape.center().y));
    assert_eq!(person.session().frame(), frame);
    person.click("Start, end and time zero");
    person.click(name);
}

/// The frames of the points on the graph, for the object chosen and the other one.
fn on_graph(person: &Person<'_>) -> [Vec<usize>; 2] {
    let session = person.session();
    let (own, other) = (session.graph().dots, session.other_dots().remove(0).1);
    [own, other].map(|dots| dots.iter().map(|dot| dot.frame).collect())
}

#[test]
fn a_part_of_the_clip_holds_for_both_objects() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    for size in [LAPTOP_AT_200, LAPTOP] {
        let mut person = Person::at(size);
        follow_one(&mut person, &clip);
        choose_here(&mut person, 10, "Start here");
        choose_here(&mut person, 30, "End here");
        // The second one is looked for in the part only.
        person.click("Add another object");
        assert_eq!(person.session().frame(), 10, "at {size}");
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        person.click_the_circle_at(places(10.0 / 60.0)[1]);
        person.wait("tracking to end", |p| p.is_tracked());
        let objects = &person.session().project().objects;
        let frames = |k: usize| Vec::from_iter(objects[k].marks.keys().copied());
        assert_eq!(frames(0), Vec::from_iter(0..FRAMES), "at {size}");
        assert_eq!(frames(1), Vec::from_iter(10..=30), "at {size}");
        assert_eq!(on_graph(&person), [frames(1), frames(1)], "at {size}");

        choose_here(&mut person, 20, "Start here");
        let part = Vec::from_iter(20..=30);
        assert_eq!(on_graph(&person), [part.clone(), part.clone()]);
        assert_eq!(person.session().clock(20), "0.000 s");
        for (object, left_out) in [(0, (0..20).chain(31..FRAMES)), (1, (10..20).chain(0..0))] {
            assert_eq!(
                drawn::points(&person, object, true),
                part,
                "{object} at {size}"
            );
            let left_out = Vec::from_iter(left_out);
            assert_eq!(drawn::points(&person, object, false), left_out, "{object}");
        }
        let table = folder.path().join(format!("{}.csv", size.x));
        person.window.state_mut().desk.save_table_to(table.clone());
        person.wait("the table", |_| {
            std::fs::read_to_string(&table).is_ok_and(|text| text.lines().count() > part.len())
        });
        let text = std::fs::read_to_string(&table).unwrap();
        assert_eq!(text.lines().count(), part.len() + 1);
        person.click("Undo");
        assert_eq!(on_graph(&person)[1], Vec::from_iter(10..=30), "at {size}");
    }
}

/// It is for the menu, whichever one that is.
#[test]
fn a_click_on_the_video_that_closes_a_menu_moves_no_point() {
    let folder = tempdir().unwrap();
    let clip = balls::two_balls(folder.path(), FRAMES, places);
    let mut person = Person::at(LAPTOP);
    follow_both(&mut person, &clip);
    person.click("Move point");
    let before = person.session().project().clone();
    let aside = Point::new(300.0, 60.0);
    for menu in ["Change Object A", "Unit of the graph"] {
        person.click(menu);
        assert!(Popup::is_any_open(&person.window.ctx), "{menu}");
        person.click_on_video(aside);
        assert!(!Popup::is_any_open(&person.window.ctx), "{menu}");
        assert_eq!(person.session().project(), &before, "{menu}");
        assert_eq!(person.session().aim(), Aim::Object(Tool::Mark), "{menu}");
    }
    person.click_on_video(aside);
    assert_ne!(person.session().project(), &before);
}
