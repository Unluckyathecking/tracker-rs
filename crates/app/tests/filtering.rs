//! A person who changes the picture to see a dim object.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{ImageData, Key, Modifiers, TexturesDelta, Vec2};
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};
use egui_kittest::{Harness, TestRenderer};
use person::sample::{graph_the_sample, open_sample};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};
use tracker_app::model::{Effect, Engine, Job, News, Tool, for_screen};
use tracker_app::native::{Native, RULE};
use tracker_app::tools;
use tracker_app::ui::{Window, theme};
use tracker_core::demo;
use tracker_core::filters::{Average, Negative, Object, Trails};
use tracker_core::filters::{Chain, Clip, Combine, Filter, FilterError, Player};
use tracker_core::image::Yuv;
use tracker_core::project::Project;
use tracker_core::video::{self, Video};

const CHANGED: &str = "Changed picture. Tracking uses the original.";
const KEPT: &str = "Original picture. The changes are kept.";
const FOLLOWED: &str = "Original picture, as tracking uses that.";
const JUDGED: &str = "Original picture, to check what tracking saw.";
const GAPS: &str =
    "Changed picture, without earlier frames that cannot be read. Tracking uses the original.";
const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];

/// Find it by what it does and not by its name.
fn take_tool(person: &mut Person<'_>) {
    person.press_with(Modifiers::COMMAND, Key::T);
    person.type_text("brightness");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some("filtering"));
}

fn add(person: &mut Person<'_>, name: &str) {
    person.click("Add a filter");
    person.click(name);
}

/// The list as it is saved, each filter with its name, settings and whether it is on.
fn saved(person: &Person<'_>) -> Vec<serde_json::Value> {
    let part: serde_json::Value = person.session().part("filtering").unwrap();
    part["all"].as_array().cloned().unwrap_or_default()
}

fn names(person: &Person<'_>) -> Vec<String> {
    let name = |one: &serde_json::Value| match &one["filter"] {
        serde_json::Value::Object(filter) => filter.keys().next().unwrap().clone(),
        other => panic!("{other}"),
    };
    saved(person).iter().map(name).collect()
}

/// In a narrow window only a screen reader and the pointer get all of it.
fn is_told(person: &Person<'_>, words: &str) -> bool {
    let has = |node: &AccessKitNode<'_>| node.label().is_some_and(|label| label == words);
    person.window.query_by(has).is_some()
}

fn waits_for(person: &mut Person<'_>, words: &str) {
    person.wait(words, |p| is_told(p, words));
}

#[test]
fn a_filter_is_added_seen_undone_and_stays_when_the_tool_is_left() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        assert!(!person.sees("Original picture"), "nobody asked for more");
        take_tool(&mut person);
        assert!(person.sees("There are no filters yet."));
        add(&mut person, "Negative");
        waits_for(&mut person, CHANGED);
        assert_eq!(names(&person), ["Negative"]);

        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(!person.sees("Changed picture"), "at {size}");
        assert!(names(&person).is_empty());
        person.press_with(Modifiers::COMMAND, Key::Y);
        waits_for(&mut person, CHANGED);

        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
        assert!(
            is_told(&person, CHANGED),
            "it is still a changed one at {size}"
        );
        person.find("Show original");
    }
}

/// With the mouse and with a key.
#[test]
fn one_press_shows_the_original_and_one_goes_back() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take_tool(&mut person);
        add(&mut person, "Negative");
        waits_for(&mut person, CHANGED);
        let picture = person.on_screen(RULE_END);
        person.click("Show original");
        waits_for(&mut person, KEPT);
        assert_eq!(person.on_screen(RULE_END), picture, "it moves at {size}");
        person.click("Show changed");
        waits_for(&mut person, CHANGED);

        person.press(Key::O);
        waits_for(&mut person, KEPT);
        // Another change is there to be seen.
        add(&mut person, "Without colour");
        waits_for(&mut person, CHANGED);
        assert_eq!(names(&person), ["Negative", "Greyscale"]);
    }
}

const RULE_END: tracker_core::geom::Point = tracker_core::geom::Point { x: 60.0, y: 60.0 };

#[test]
fn filters_are_turned_off_put_in_another_order_and_removed_with_keys_alone() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take_tool(&mut person);
        for name in ["Negative", "Brightness and contrast"] {
            person.tab_to("Add a filter");
            person.press(Key::Enter);
            person.tab_to(name);
            person.press(Key::Enter);
        }
        person.press(Key::Escape);
        if person.session().in_hand().is_none() {
            take_tool(&mut person);
        }
        assert_eq!(names(&person), ["Negative", "Levels"], "at {size}");

        person.tab_to("Earlier: 2. Brightness and contrast");
        person.press(Key::Enter);
        assert_eq!(names(&person), ["Levels", "Negative"]);
        // The keyboard has gone along, so that the same key takes it back.
        person.press(Key::Enter);
        assert_eq!(names(&person), ["Negative", "Levels"], "at {size}");

        person.tab_to("2. Contrast");
        let before = saved(&person)[1]["filter"]["Levels"]["contrast"].as_f64();
        for _ in 0..3 {
            person.press(Key::ArrowRight);
        }
        let after = saved(&person)[1]["filter"]["Levels"]["contrast"].as_f64();
        assert!(after > before, "{before:?} {after:?}");

        person.tab_to("1. Negative");
        person.press(Key::Space);
        assert_eq!(saved(&person)[0]["is_on"], false);
        assert_eq!(saved(&person)[1]["is_on"], true);
        person.tab_to("Remove: 2. Brightness and contrast");
        person.press(Key::Enter);
        assert_eq!(names(&person), ["Negative"]);
        // With nothing on, there is only the original.
        assert!(!person.sees("Changed picture") && !person.sees("Show original"));
    }
}

#[test]
fn a_dragged_slider_is_one_step_to_undo() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    take_tool(&mut person);
    add(&mut person, "Brightness and contrast");
    let slider = person.window.get_by_label("1. Brightness").rect();
    let (from, to) = (slider.left_center(), slider.right_center());
    let half = from + (to - from) * 0.3;
    person.drag_slowly(from + Vec2::X * 4.0, half);
    let brightness = |person: &Person<'_>| {
        let brightness = &saved(person)[0]["filter"]["Levels"]["brightness"];
        brightness.as_f64().unwrap()
    };
    assert!(brightness(&person) != 0.0);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert_eq!(brightness(&person), 0.0);
    person.press_with(Modifiers::COMMAND, Key::Z);
    assert!(names(&person).is_empty());
}

/// Whether or not the tool is in hand.
#[test]
fn every_caution_is_shown() {
    for size in SIZES {
        let mut person = Person::at(size);
        open_sample(&mut person);
        take_tool(&mut person);
        for name in ["Trails", "Shadows and highlights"] {
            add(&mut person, name);
        }
        let effects = person.session().effects();
        let cautions = effects[0].cautions.clone();
        assert_eq!(cautions.len(), 2, "{cautions:?}");
        for caution in &cautions {
            assert!(person.sees(caution), "{caution}");
        }
        person.press(Key::Escape);
        assert!(!person.sees(&cautions[0]));
        person.click("Careful");
        for caution in &cautions {
            let told = person.window.get_by_label_contains(caution).rect();
            let window = person.window.ctx.content_rect();
            assert!(window.contains_rect(told), "{told:?} at {size}");
        }
    }
}

#[test]
fn tracking_uses_the_original_and_says_so() {
    let mut plain = Person::at(LAPTOP);
    graph_the_sample(&mut plain);

    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    take_tool(&mut person);
    add(&mut person, "Take away the background");
    waits_for(&mut person, CHANGED);
    person.press(Key::Escape);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    let seen = std::cell::Cell::new(false);
    person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to end", |p| {
        seen.set(seen.get() || is_told(p, FOLLOWED));
        p.is_tracked()
    });
    assert!(seen.get(), "it was said while the ball was followed");
    // The ball was fast, so the place on show is one to check.
    waits_for(&mut person, JUDGED);
    person.press(Key::Home);
    waits_for(&mut person, CHANGED);
    let marks = |person: &Person<'_>| person.session().object().marks.clone();
    let (plain, changed) = (marks(&plain), marks(&person));
    assert!(plain.len() > 30 && plain.keys().eq(changed.keys()));
    for (one, other) in plain.values().zip(changed.values()) {
        // The click was not on quite the same place, as the video has a little less room.
        assert!(one.pixel.distance(other.pixel) < 0.001, "{one:?} {other:?}");
    }
}

struct Truth {
    own: Vec<Arc<Yuv>>,
    clip: Clip,
}

impl Truth {
    fn of(path: &std::path::Path) -> Self {
        let video = Video::open(path).unwrap();
        let frames = video.frames(0, video::Picture::Yuv).unwrap();
        let own = frames.map(|f| Arc::new(f.unwrap().into_yuv().unwrap()));
        Self {
            own: own.collect(),
            clip: Clip {
                width: video.width,
                height: video.height,
                frames: video.frame_count(),
            },
        }
    }

    /// As it goes to the screen, from a player that has made no other picture.
    fn shown(&self, filters: &[Filter], frame: usize) -> Vec<u8> {
        let mut player = Player::new(Chain::new(filters, self.clip).unwrap());
        let fetch = |frame: usize| Ok::<_, FilterError>(self.own[frame].clone());
        for_screen(&player.picture(frame, fetch).unwrap()).rgba
    }
}

/// Keeps the last picture of this size that went to the screen.
struct Watcher {
    size: [usize; 2],
    last: Rc<RefCell<Vec<u8>>>,
}

impl TestRenderer for Watcher {
    fn handle_delta(&mut self, delta: &mut TexturesDelta) {
        for delta in delta.set.values().flatten() {
            let ImageData::Color(image) = &delta.image;
            if image.resolution() == self.size {
                let bytes = image.pixels().iter().flat_map(|p| p.to_array());
                *self.last.borrow_mut() = bytes.collect();
            }
        }
        delta.clear();
    }
}

/// Also for filters that need other frames, wherever the clip goes.
#[test]
fn every_picture_is_that_of_its_frame() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.mp4");
    demo::write(&path).unwrap();
    let truth = Truth::of(&path);
    let filters = [
        Filter::Average(Average {
            frames: 4,
            combine: Combine::Mean,
        }),
        Filter::Trails(Trails {
            frames: 6,
            object: Object::Dark,
        }),
        Filter::Negative(Negative {}),
    ];
    let list = filters
        .iter()
        .map(|filter| serde_json::json!({ "filter": filter, "is_on": true }));
    let part = serde_json::json!({ "all": list.collect::<Vec<_>>() });
    let on_screen = Rc::<RefCell<_>>::default();
    let mut window = Window::with_tools(Box::new(Native::new(Arc::new(|| {}))), tools::all);
    window.desk.open_file(path);
    let watcher = Watcher {
        size: [truth.clip.width, truth.clip.height],
        last: on_screen.clone(),
    };
    let mut window = Harness::builder()
        .with_size(LAPTOP)
        .with_context_setup(theme::apply)
        .renderer(watcher)
        .build_ui_state(
            |ui, window: &mut Window| {
                window.exchange(ui.ctx());
                window.ui(ui);
            },
            window,
        );
    // Look at every drawing, and not only at the last one.
    let look_until = |window: &mut Harness<'_, Window>, until: &dyn Fn(&Window) -> bool| {
        let start = Instant::now();
        while !until(window.state()) {
            assert!(start.elapsed() < Duration::from_secs(60));
            sleep(Duration::from_millis(1));
            window.step();
        }
    };
    look_until(&mut window, &|w| w.desk.session().is_some());
    let session = window.state_mut().desk.session_mut().unwrap();
    session.set_part("filtering", "", &part).unwrap();
    window.step();
    let last = truth.own.len() - 1;
    let words = |node: &AccessKitNode<'_>| node.label().is_some_and(|label| label == CHANGED);
    let mut is_first = true;
    for frame in [0, 30, 31, 32, 29, 28, 27, 10, last, last - 1, 3, 2, 1, 0] {
        let session = window.state_mut().desk.session_mut().unwrap();
        session.show(frame);
        if std::mem::take(&mut is_first) {
            // The original of the same frame is there before it.
            let start = Instant::now();
            while window.query_by(words).is_none() {
                assert!(start.elapsed() < Duration::from_secs(60));
                window.step();
            }
        }
        window.step();
        look_until(&mut window, &Window::is_up_to_date);
        let right = truth.shown(&filters, frame);
        assert!(*on_screen.borrow() == right, "frame {frame}");
        assert!(window.query_by(words).is_some());
    }
}

/// Writes down what the window asks for, and what it hears.
struct Listener {
    own: Native,
    said: Rc<RefCell<Vec<&'static str>>>,
}

impl Engine for Listener {
    fn start(&mut self, job: Job) {
        match &job {
            Job::Show { .. } => self.said.borrow_mut().push("asks for originals"),
            Job::Paint { .. } => self.said.borrow_mut().push("asks for changed ones"),
            _ => {}
        }
        self.own.start(job);
    }

    fn news(&mut self) -> Option<News> {
        let news = self.own.news();
        if matches!(news, Some(News::Painted { .. })) {
            self.said.borrow_mut().push("has a changed one");
        }
        news
    }
}

/// Both at once would take turns, and the one that is waited for would come later.
#[test]
fn after_a_jump_the_changed_picture_comes_before_any_originals() {
    let (folder, _) = folder_with_clip();
    let said = Rc::<RefCell<Vec<_>>>::default();
    let engine = Listener {
        own: Native::new(Arc::new(|| {})),
        said: said.clone(),
    };
    let mut person = Person::with(LAPTOP, Box::new(engine));
    person.drop_file(&folder.path().join("a.mp4"));
    person.wait("the clip", |p| p.shows_video());
    take_tool(&mut person);
    add(&mut person, "Negative");
    waits_for(&mut person, CHANGED);
    // None but the nearest are held, so that a jump has to ask.
    let last = person.session().clip.last();
    said.borrow_mut().clear();
    person.press(Key::End);
    person.wait("the picture", |p| p.window.state().is_up_to_date());
    assert_eq!(person.session().frame(), last);
    let said = said.borrow();
    let is_asked = |one: &&'static str| *one == "asks for changed ones";
    // Those of the request before may still come.
    let before = said.split(is_asked).next().unwrap();
    assert!(!before.contains(&"asks for originals"), "{said:?}");
    let then = said.get(before.len() + 1);
    assert_eq!(then, Some(&"has a changed one"), "{said:?}");
}

fn folder_with_clip() -> (tempfile::TempDir, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    demo::write(&folder.path().join("a.mp4")).unwrap();
    let file = folder.path().join("mine.motion");
    (folder, file)
}

#[test]
fn the_filters_are_saved_and_come_back() {
    let (folder, file) = folder_with_clip();
    let mut person = Person::at(LAPTOP);
    person.drop_file(&folder.path().join("a.mp4"));
    person.wait("the clip", |p| p.shows_video());
    take_tool(&mut person);
    add(&mut person, "Negative");
    add(&mut person, "Trails");
    person.click("1. Negative");
    let list = saved(&person);
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    drop(person);

    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project", |p| p.shows_video());
    assert_eq!(saved(&person), list);
    waits_for(&mut person, CHANGED);
    assert!(!person.session().is_unsaved(), "to see it is no change");
}

#[test]
fn a_project_with_damaged_numbers_shows_the_original_and_keeps_them() {
    let (folder, file) = folder_with_clip();
    let mut person = Person::at(LAPTOP);
    person.drop_file(&folder.path().join("a.mp4"));
    person.wait("the clip", |p| p.shows_video());
    take_tool(&mut person);
    add(&mut person, "Brightness and contrast");
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    drop(person);
    let text = std::fs::read_to_string(&file).unwrap();
    let good: serde_json::Value = serde_json::from_str(&text).unwrap();

    let levels = |brightness: serde_json::Value| serde_json::json!({ "Levels": { "brightness": brightness, "contrast": 1.0 } });
    let on = |filter| serde_json::json!({ "all": [{ "filter": filter, "is_on": true }] });
    let too_many = vec![
        serde_json::json!({
            "filter": { "Negative": {} }, "is_on": false
        });
        17
    ];
    for damaged in [
        on(levels(serde_json::json!(1e9))),
        on(levels(serde_json::json!("20"))),
        on(levels(serde_json::json!(null))),
        on(serde_json::json!({ "Average": { "frames": 4_000_000_000_u64, "combine": "Mean" } })),
        on(serde_json::json!({ "Background": { "frame": 100_000, "object": "Light" } })),
        on(serde_json::json!({ "Background": { "frame": -1, "object": "Light" } })),
        on(serde_json::json!({ "Zoom": { "by": 2 } })),
        on(serde_json::json!({ "Negative": { "strength": 2 } })),
        serde_json::json!({ "all": too_many }),
        serde_json::json!({ "all": 5 }),
    ] {
        let mut project = good.clone();
        project["tools"]["filtering"] = damaged.clone();
        std::fs::write(&file, project.to_string()).unwrap();
        let mut person = Person::at(LAPTOP);
        person.drop_file(&file);
        person.wait("the project", |p| p.shows_video());
        assert!(!person.sees("Changed picture"), "{damaged}");
        person.click("Tools");
        person.type_text("Change the picture");
        let button = person.window.get_by_label("Change the picture");
        assert!(button.accesskit_node().is_disabled(), "{damaged}");
        person.click("Close");
        // Whatever else is saved, it stays as it was.
        let desk = &mut person.window.state_mut().desk;
        desk.session_mut().unwrap().set_window(7);
        desk.save_to(file.clone());
        person.wait("saving", |p| !p.session().is_unsaved());
        let kept = Project::open(&file).unwrap();
        assert_eq!(*kept.tools["filtering"], damaged);
    }
}

/// The click means a place in the video, whatever is made of its colours.
#[test]
fn marks_by_hand_go_where_they_are_put_on_the_changed_picture() {
    let mut person = Person::at(LAPTOP);
    open_sample(&mut person);
    take_tool(&mut person);
    add(&mut person, "Brightness and contrast");
    person.press(Key::Escape);
    waits_for(&mut person, CHANGED);
    let session = person.window.state_mut().desk.session_mut().unwrap();
    session.skip_length();
    session.use_tool(Some(Tool::Mark));
    person.look();
    for k in 0..3 {
        let frame = person.session().frame();
        let at = tracker_core::geom::Point::new(200.0 + 10.0 * f64::from(k), 200.0);
        person.wait("the picture", |p| p.window.state().is_up_to_date());
        person.click_on_video(at);
        let mark = person.session().object().marks[&frame];
        assert!(mark.pixel.distance(at) < 1.0, "{mark:?}");
    }
    assert!(is_told(&person, CHANGED));
}

/// Some filters show an object where it was a little earlier.
#[test]
fn what_tracking_found_is_judged_on_the_original() {
    let (folder, file) = folder_with_clip();
    let mut person = Person::at(LAPTOP);
    person.drop_file(&folder.path().join("a.mp4"));
    person.wait("the clip", |p| p.shows_video());
    take_tool(&mut person);
    add(&mut person, "Negative");
    person.press(Key::Escape);
    waits_for(&mut person, CHANGED);
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    let ball = person.on_screen(demo::pixel(0.0));
    person.click_at(ball);
    person.wait("the question", |p| p.session().offered().is_some());
    waits_for(&mut person, JUDGED);
    // There is no way back to the changed one before the answer.
    person.press(Key::O);
    assert!(is_told(&person, JUDGED));
    assert_eq!(person.on_screen(demo::pixel(0.0)), ball, "it moved");
    person.click_at(ball);
    person.wait("tracking to end", |p| p.is_tracked());
    person.window.state_mut().desk.save_to(file.clone());
    person.wait("saving", |p| !p.session().is_unsaved());
    drop(person);

    let text = std::fs::read_to_string(&file).unwrap();
    let mut project: serde_json::Value = serde_json::from_str(&text).unwrap();
    project["objects"][0]["to_check"] = serde_json::json!([8, 20]);
    std::fs::write(&file, project.to_string()).unwrap();
    for size in SIZES {
        let mut person = Person::at(size);
        person.drop_file(&file);
        person.wait("the project", |p| p.shows_video());
        assert_eq!(person.session().to_check(), [8, 20]);
        waits_for(&mut person, CHANGED);
        if person
            .window
            .query_by_label("Next place to check")
            .is_none()
        {
            person.click("Show the places to check");
        }
        person.click("Next place to check");
        assert_eq!(person.session().frame(), 8);
        waits_for(&mut person, JUDGED);
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        person.click("This is right");
        assert_eq!(person.session().to_check(), [20], "at {size}");
        waits_for(&mut person, JUDGED);
        // Any other frame is as before.
        person.press(Key::Home);
        waits_for(&mut person, CHANGED);
    }
}

/// Makes the pictures that come from the painter look as in a clip with damage.
struct Damaged(Native);

impl Engine for Damaged {
    fn start(&mut self, job: Job) {
        self.0.start(job);
    }

    fn news(&mut self) -> Option<News> {
        let mut news = self.0.news();
        if let Some(News::Painted { has_gaps, .. }) = &mut news {
            *has_gaps = true;
        }
        news
    }
}

#[test]
fn a_picture_made_without_some_frames_says_so() {
    for size in SIZES {
        let engine = Damaged(Native::new(Arc::new(|| {})));
        let mut person = Person::with(size, Box::new(engine));
        open_sample(&mut person);
        take_tool(&mut person);
        add(&mut person, "Trails");
        waits_for(&mut person, GAPS);
        person.find("Show original");
    }
}

/// Paints for ever, and notes how many effects each request has.
struct Slow {
    own: Native,
    asked: Rc<RefCell<Vec<Effect>>>,
}

impl Engine for Slow {
    fn start(&mut self, job: Job) {
        match job {
            Job::Paint { effects, .. } => self.asked.borrow_mut().extend(effects),
            job => self.own.start(job),
        }
    }

    fn news(&mut self) -> Option<News> {
        self.own.news()
    }
}

#[test]
fn a_filter_that_takes_long_can_be_given_up_for_another() {
    let asked = Rc::<RefCell<Vec<_>>>::default();
    let engine = Slow {
        own: Native::new(Arc::new(|| {})),
        asked: asked.clone(),
    };
    let mut person = Person::with(LAPTOP, Box::new(engine));
    open_sample(&mut person);
    take_tool(&mut person);
    add(&mut person, "Trails");
    person.wait("the first request", |_| asked.borrow().len() == 1);
    add(&mut person, "Negative");
    person.wait("another", |_| asked.borrow().len() > 1);
    assert!(asked.borrow()[0] != asked.borrow()[1]);
}

#[test]
fn saving_a_video_says_that_it_shows_the_original() {
    const NOTE: &str = "The video shows the original picture, and not the changed one.";
    let mut person = Person::at(LAPTOP);
    graph_the_sample(&mut person);
    let take_film = |person: &mut Person<'_>| {
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("export film");
        person.press(Key::Enter);
        person.find("Save the video…");
    };
    take_film(&mut person);
    assert!(!person.sees(NOTE), "there is only one");
    take_tool(&mut person);
    add(&mut person, "Negative");
    take_film(&mut person);
    assert!(person.sees(NOTE));
}
