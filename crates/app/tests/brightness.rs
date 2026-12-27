//! A person with the brightness tool: fringes along a line, and a lamp that flashes.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

#[allow(dead_code, reason = "only the clip is needed here")]
mod gap;

use eframe::egui::{Event, Key, Modifiers, Vec2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::{go_to, graph_the_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::path::{Path, PathBuf};
use tracker_app::model::Aim;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::table::Cells;
use tracker_core::video::{Codec, encode};

const SIZE: (usize, usize) = (640, 480);
const FRAMES: usize = 48;
/// Pixels from one fringe to the next.
const EACH: f64 = 40.0;
/// The middle of the lamp. It is on for six frames, and then off for six.
const LAMP: Point = Point { x: 320.0, y: 360.0 };

const LINE: (Point, Point) = (Point { x: 100.0, y: 100.0 }, Point { x: 500.0, y: 100.0 });
/// Within the lamp.
const BOX: (Point, Point) = (Point { x: 300.0, y: 340.0 }, Point { x: 340.0, y: 380.0 });

fn is_lit(frame: usize) -> bool {
    (frame / 6).is_multiple_of(2)
}

fn grey(frame: usize, at: Point) -> f64 {
    if at.y < 200.0 {
        120.0 + 80.0 * (std::f64::consts::TAU * at.x / EACH).cos()
    } else if at.distance(LAMP) < 50.0 {
        if is_lit(frame) { 255.0 } else { 40.0 }
    } else {
        20.0
    }
}

/// Fringes that stay, over a lamp that flashes.
fn film(folder: &Path) -> PathBuf {
    let path = folder.join("fringes and a lamp.mkv");
    let picture = |frame: usize| {
        let (w, h) = SIZE;
        let mut data = vec![128; Yuv::byte_len(w, h)];
        for (k, stored) in data[..w * h].iter_mut().enumerate() {
            let at = Point::new((k % w) as f64 + 0.5, (k / w) as f64 + 0.5);
            *stored = (16.0 + grey(frame, at) * 219.0 / 255.0).round() as u8;
        }
        Yuv::new(w, h, data).unwrap()
    };
    let pictures = (0..FRAMES).map(picture);
    encode(&path, 24.0, Codec::Lossless, None, pictures).unwrap();
    path
}

fn open(size: Vec2, folder: &Path) -> Person<'static> {
    let mut person = Person::at(size);
    person.drop_file(&film(folder));
    person.wait("the clip to open", |p| p.shows_video());
    person
}

/// Find it by another name than its own.
fn take_brightness(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("fringes");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("brightness"));
}

fn texts(person: &Person<'_>) -> Vec<String> {
    let all = person.window.query_all_by(|_| true);
    let values = all.filter_map(|node| node.accesskit_node().value());
    values.map(|text| text.replace('\u{a0}', " ")).collect()
}

/// The text that stands under this one.
fn under(person: &Person<'_>, name: &str) -> Option<String> {
    let texts = texts(person);
    let at = texts.iter().position(|text| text == name)?;
    // A text can be there twice, as a label and as what is in it.
    texts[at..].iter().find(|text| *text != name).cloned()
}

fn number(text: &str) -> f64 {
    let text = text.trim_start_matches('(');
    let end = text.find(' ').unwrap_or(text.len());
    text[..end].parse().unwrap_or_else(|_| panic!("{text}"))
}

fn spacing(person: &mut Person<'_>) -> String {
    let name = "Distance between fringes";
    person.wait("the fringes", |p| under(p, name).is_some());
    under(person, name).unwrap()
}

fn wait_for_reading(person: &mut Person<'_>) {
    person.wait("the clip to be read", |p| {
        under(p, "Mean brightness in this frame").is_some_and(|text| text != "not read")
            && p.window.query_by_label("Stop reading").is_none()
            && !p.session().is_working("brightness")
    });
}

#[test]
fn a_line_across_fringes_gives_their_distance_and_is_undone_and_left() {
    let folder = tempfile::tempdir().unwrap();
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = open(size, folder.path());
        take_brightness(&mut person);
        assert!(person.sees("A line shows the brightness along it"));
        person.drag_on_video(LINE.0, LINE.1);
        let told = spacing(&mut person);
        assert!(told.contains('±') && told.ends_with(" px"), "{told}");
        assert!((number(&told) - EACH).abs() < 0.1, "{told} at {size}");
        assert!(person.sees("From 10 peaks"), "{:?}", texts(&person));
        // The main number is in sight without scrolling.
        let label = person.window.get_by_label("Distance between fringes");
        assert!(person.window.ctx.content_rect().contains_rect(label.rect()));
        assert!(person.sees("It is not in proportion to the light"));

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.sees("A line shows the brightness along it"));
        assert_eq!(person.session().aim(), Aim::InHand);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(spacing(&mut person), told);
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        assert!(!person.session().project().tools.is_empty());
    }
}

/// Turned to negative, the line would have 9 peaks between its ends.
#[test]
fn a_changed_picture_is_not_what_is_measured() {
    let folder = tempfile::tempdir().unwrap();
    let mut person = open(LAPTOP, folder.path());
    person.click("Tools");
    person.type_text("negative");
    person.press(Key::Enter);
    person.click("Add a filter");
    person.click("Negative");
    person.wait("the changed picture", |p| p.sees("Changed picture"));
    take_brightness(&mut person);
    person.drag_on_video(LINE.0, LINE.1);
    let told = spacing(&mut person);
    assert!((number(&told) - EACH).abs() < 0.1, "{told}");
    assert!(person.sees("From 10 peaks"), "{:?}", texts(&person));
    // In another frame too, whose changed picture comes later than the original.
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().show(9);
    person.wait("the next picture", |p| {
        p.sees("Changed picture") && p.sees("From 10 peaks")
    });
}

#[test]
fn a_lamp_is_followed_through_the_clip() {
    let folder = tempfile::tempdir().unwrap();
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = open(size, folder.path());
        take_brightness(&mut person);
        person.click("Rectangle");
        person.drag_on_video(BOX.0, BOX.1);
        wait_for_reading(&mut person);
        for (frame, value) in [(0, 255.0), (7, 40.0), (13, 255.0)] {
            let desk = &mut person.window.state_mut().desk;
            desk.session_mut().unwrap().show(frame);
            person.look();
            let told = under(&person, "Mean brightness in this frame").unwrap();
            assert!((number(&told) - value).abs() < 1.0, "{told} in {frame}");
        }
        assert!(person.sees("overexposed in 24 of 48 frames"));

        // What was read stays, so undoing and putting it back need no second reading.
        person.press_with(Modifiers::COMMAND, Key::Z);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert!(!person.session().is_working("brightness"));
        assert!(person.window.query_by_label("Read every frame").is_none());
    }
}

#[test]
fn a_click_on_the_graph_goes_to_that_frame() {
    let folder = tempfile::tempdir().unwrap();
    let mut person = open(LAPTOP, folder.path());
    take_brightness(&mut person);
    person.click("Ellipse");
    person.drag_on_video(BOX.0, BOX.1);
    wait_for_reading(&mut person);
    let graph = person.find("Small graph of brightness in Region 1");
    person.click_at(graph);
    let frame = person.session().frame();
    assert!((10..38).contains(&frame), "{frame}");
}

/// No mouse at all.
#[test]
fn a_line_can_be_drawn_and_moved_with_the_keyboard() {
    let folder = tempfile::tempdir().unwrap();
    let mut person = open(LAPTOP, folder.path());
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("brightness");
    person.press(Key::Enter);
    person.tab_to("Video. ");
    go_to(&mut person, Point::new(320.0, 240.0), LINE.0);
    person.press(Key::Enter);
    go_to(&mut person, LINE.0, LINE.1);
    person.press(Key::Enter);
    let told = spacing(&mut person);
    assert!((number(&told) - EACH).abs() < 0.1, "{told}");
    let drawn = person.session().project().tools.clone();

    // Down at the lower end, the line is at 45 degrees and the fringes read further apart.
    person.tab_to("Line 1, second end");
    for _ in 0..8 {
        person.press_with(Modifiers::SHIFT, Key::ArrowDown);
    }
    let slant = (400.0_f64.hypot(80.0) / 400.0) * EACH;
    person.wait("the line to be read again", |p| {
        under(p, "Distance between fringes").is_some_and(|t| (number(&t) - slant).abs() < 0.15)
    });
    person.press(Key::Escape);
    assert_eq!(person.session().in_hand(), None);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().project().tools, drawn);
}

#[test]
fn escape_forgets_half_a_line_and_gives_the_clicks_back() {
    let folder = tempfile::tempdir().unwrap();
    let mut person = open(LAPTOP_AT_200, folder.path());
    let before = person.session().aim();
    take_brightness(&mut person);
    person.click_on_video(LINE.0);
    person.press(Key::Escape);
    assert_eq!(person.session().aim(), before);
    take_brightness(&mut person);
    person.click_on_video(LINE.1);
    assert!(person.session().project().tools.is_empty());
}

/// Nothing starts to read the clip only because the tool was opened.
#[test]
fn it_is_saved_with_the_project_and_read_again_when_asked() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("lamp.motion");
    let mut person = open(LAPTOP, folder.path());
    take_brightness(&mut person);
    person.drag_on_video(LINE.0, LINE.1);
    person.click("Ellipse");
    person.drag_on_video(BOX.0, BOX.1);
    wait_for_reading(&mut person);
    let project = person.session().project().clone();
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());

    let mut later = Person::at(LAPTOP);
    later.drop_file(&file);
    later.wait("the project", |p| p.shows_video());
    assert_eq!(later.session().project().tools, project.tools);
    take_brightness(&mut later);
    for _ in 0..5 {
        later.look();
    }
    assert!(!later.session().is_working("brightness"));
    assert_eq!(
        under(&later, "Mean brightness in this frame").unwrap(),
        "not read"
    );
    later.click("Read every frame");
    wait_for_reading(&mut later);
    later.click("Line 1");
    let told = spacing(&mut later);
    assert!((number(&told) - EACH).abs() < 0.1, "{told}");
}

/// Anybody may have changed the file.
#[test]
fn damaged_numbers_are_refused_and_the_rest_still_works() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("lamp.motion");
    let mut person = open(LAPTOP, folder.path());
    take_brightness(&mut person);
    person.drag_on_video(LINE.0, LINE.1);
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    let sound = std::fs::read_to_string(&file).unwrap();
    let part = sound.find("\"brightness\"").unwrap();
    let (before, part) = sound.split_at(part);
    let start = part.find("\"width\"").unwrap();
    let digit = start + part[start..].find(|c: char| c.is_ascii_digit()).unwrap();
    let negative = format!("{}-{}", &part[..digit], &part[digit..]);
    let huge = format!("{}1e6{}", &part[..digit], &part[digit + 3..]);
    let renamed = part.replacen("\"width\"", "\"breadth\"", 1);
    for (damaged, why) in [
        (negative, "make no sense, so they are not shown"),
        (huge, "make no sense, so they are not shown"),
        (renamed, "cannot be read"),
    ] {
        std::fs::write(&file, format!("{before}{damaged}")).unwrap();
        let mut later = Person::at(LAPTOP);
        later.drop_file(&file);
        later.wait("the project", |p| p.shows_video());
        let saved = later.session().project().tools.clone();
        assert_eq!(saved.len(), 1);
        later.click("Tools");
        // Enter takes the next tool that can be used, and only this one has this word.
        later.type_text("fringes");
        assert!(later.sees(why), "{why} in {:?}", texts(&later));
        let button = later.window.get_by_label("Brightness");
        assert!(button.accesskit_node().is_disabled());
        later.press(Key::Enter);
        assert_eq!(later.session().in_hand(), None);
        assert_eq!(later.session().project().tools, saved);
    }
}

#[test]
fn a_region_has_a_column_beside_the_points() {
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    take_brightness(&mut person);
    person.click("Rectangle");
    person.drag_on_video(Point::new(300.0, 100.0), Point::new(360.0, 160.0));
    let column = |person: &Person<'_>| person.session().tool_columns()[0].clone();
    assert_eq!(column(&person).name, "Brightness in region 1");
    assert!(matches!(column(&person).cells, Cells::Text(_)));
    wait_for_reading(&mut person);
    let read = column(&person);
    assert_eq!(read.len(), person.session().analysis().rows.len());
    for row in 0..read.len() {
        let value = read.value(row).expect("every frame was read");
        assert!((0.0..=255.0).contains(&value.value()) && value.half().is_none());
    }
    assert!(read.note.starts_with("Brightness: ") && read.note.contains("not in proportion"));
    let text = person.session().table_text();
    assert!(
        text.lines()
            .next()
            .unwrap()
            .contains("Brightness in region 1")
    );
}

/// Long enough to do something while it is read.
fn open_long(folder: &Path) -> Person<'static> {
    let path = folder.join("long.mkv");
    let picture = |frame: usize| {
        let mut data = vec![128; Yuv::byte_len(320, 240)];
        data[..320 * 240].fill(50 + (frame % 100) as u8);
        Yuv::new(320, 240, data).unwrap()
    };
    let pictures = (0..6000).map(picture);
    encode(&path, 100.0, Codec::Lossless, None, pictures).unwrap();
    let mut person = Person::at(LAPTOP);
    person.drop_file(&path);
    person.wait("the clip to open", |p| p.shows_video());
    take_brightness(&mut person);
    person.click("Rectangle");
    // Nearly all of the picture, so that it takes a while.
    person.drag_on_video(Point::new(5.0, 5.0), Point::new(315.0, 235.0));
    person.wait("some of it", |p| {
        p.window.query_by_label("Stop reading").is_some()
    });
    person
}

#[test]
fn a_region_that_is_gone_is_not_read_any_more() {
    let folder = tempfile::tempdir().unwrap();
    let mut person = open_long(folder.path());
    let button = person.window.get_by_label("Delete Region 1");
    button.scroll_to_me();
    person.look();
    person.click("Delete Region 1");
    person.look();
    assert!(person.session().project().tools.is_empty() || !person.sees("Region 1"));
    assert!(!person.session().has_work());
    // It comes back with what had been read, and the rest can be asked for.
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(!person.session().has_work());
    person.find("Read every frame");

    // The same if drawing it is undone, while it is read.
    person.click("Read every frame");
    person.wait("reading", |p| p.session().is_working("brightness"));
    person.press_with(Modifiers::COMMAND, Key::Z);
    person.look();
    assert!(!person.session().has_work());
}

/// The peaks of another frame would be taken for those of this one.
#[test]
fn a_frame_that_cannot_be_read_has_no_peaks() {
    let mut person = Person::with(LAPTOP, Box::new(gap::Gap::new()));
    person.wait("the clip to open", |p| p.shows_video());
    take_brightness(&mut person);
    person.drag_on_video(Point::new(5.0, 20.0), Point::new(60.0, 20.0));
    person.wait("the line", |p| p.sees("No peak stands clear"));
    let step = |person: &mut Person<'_>, frame| {
        let desk = &mut person.window.state_mut().desk;
        desk.session_mut().unwrap().show(frame);
        person.look();
    };
    step(&mut person, gap::MISSING);
    assert!(person.sees("could not be read, so it has no brightness"));
    assert!(!person.sees("No peak stands clear") && !person.sees("Copy numbers"));
    step(&mut person, gap::MISSING + 1);
    person.wait("the line again", |p| p.sees("No peak stands clear"));
}

/// The window goes on while a clip is read, and what was read until then is kept.
#[test]
fn reading_can_be_stopped_and_goes_on_from_there() {
    let folder = tempfile::tempdir().unwrap();
    let mut person = open_long(folder.path());
    person.click("Stop reading");
    person.wait("it to stop", |p| !p.session().is_working("brightness"));
    person.find("Read every frame");
    person.click("Read every frame");
    // It goes on without the tool, and says so on the video.
    person.press(Key::Escape);
    assert!(person.session().is_working("brightness"));
    person.wait("the rest", |p| !p.session().is_working("brightness"));
    take_brightness(&mut person);
    assert!(person.window.query_by_label("Read every frame").is_none());
    assert_ne!(
        under(&person, "Mean brightness in this frame").unwrap(),
        "not read"
    );
}

#[test]
fn the_width_and_the_colour_are_steps_to_undo() {
    let folder = tempfile::tempdir().unwrap();
    let mut person = open(LAPTOP, folder.path());
    take_brightness(&mut person);
    person.drag_on_video(LINE.0, LINE.1);
    spacing(&mut person);
    let drawn = person.session().project().tools.clone();
    let field = person.find("Average over");
    person.drag(field, field + vec2(60.0, 0.0));
    assert_ne!(person.session().project().tools, drawn);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().project().tools, drawn);

    let menu = person.find("Colour to look at");
    person.click_at(menu);
    person.click("Red");
    assert_ne!(person.session().project().tools, drawn);
    // The picture has no colours, so red is as bright as all of them.
    let told = spacing(&mut person);
    assert!((number(&told) - EACH).abs() < 0.1, "{told}");
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(person.session().project().tools, drawn);
    // Nothing stays pressed.
    person.window.event(Event::PointerGone);
    person.look();
}

/// Whatever stands for the decimals, one number with three figures after it can mean two things.
#[test]
fn a_width_that_could_mean_two_things_is_asked_about() {
    use tracker_core::notation::{self, Decimal, Notation, Style};
    let folder = tempfile::tempdir().unwrap();
    let mut person = open(LAPTOP, folder.path());
    take_brightness(&mut person);
    person.drag_on_video(LINE.0, LINE.1);
    spacing(&mut person);
    let retype = |person: &mut Person<'_>, text: &str| {
        let field = person.find("Average over");
        person.click_at(field);
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text(text);
        person.press(Key::Enter);
        person.look();
    };
    let drawn = person.session().project().tools.clone();
    for (decimal, unclear, asked, clear) in [
        (
            Decimal::Point,
            "1,234",
            "1,234 could mean 1234 or 1.234",
            "2.5",
        ),
        (
            Decimal::Comma,
            "1.234",
            "1.234 could mean 1234 or 1,234",
            "2,5",
        ),
    ] {
        notation::set_style(Style::with(decimal));
        retype(&mut person, unclear);
        assert_eq!(person.session().project().tools, drawn);
        assert!(person.sees(asked), "{:#?}", texts(&person));
        retype(&mut person, clear);
        assert!(!person.sees("could mean"));
        let saved: serde_json::Value = person.session().part("brightness").unwrap();
        assert!(saved.to_string().contains("\"width\":2.5"), "{saved}");
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project().tools, drawn);
    }
    notation::set(Notation::default());
}
