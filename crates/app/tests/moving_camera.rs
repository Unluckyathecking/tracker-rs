//! A person takes out the motion of a camera that was held in the hand.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::epaint::ClippedShape;
use eframe::egui::{Key, Modifiers, Pos2, Shape, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::sample::go_to;
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};
use tracker_app::model::Session;
use tracker_app::tools::Plugin;
use tracker_core::analysis::Quantity;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::notation::{self, Angle, Decimal, Notation, Style, Units};
use tracker_core::project::UNITS;
use tracker_core::synth::Noise;
use tracker_core::trail::{Label, Labels, Reach, Trail};
use tracker_core::video::{Codec, encode};

const KEY: &str = "steady_camera";
const FRAMES: usize = 45;
const RATE: f64 = 30.0;
const METRE: f64 = 200.0;
const G: f64 = 9.81;
/// The rule of one metre on the wall.
const RULE: (Point, Point) = (Point { x: 220.0, y: 430.0 }, Point { x: 420.0, y: 430.0 });
const SIGNS: [Point; 4] = [
    Point { x: 90.0, y: 90.0 },
    Point { x: 540.0, y: 80.0 },
    Point { x: 80.0, y: 390.0 },
    Point { x: 550.0, y: 380.0 },
];

fn ball(t: f64) -> Point {
    let up = 5.6 * t - 0.5 * G * t * t;
    Point::new(170.0 + METRE * 1.1 * t, 380.0 - METRE * up)
}

/// Where a place on the wall is in the picture of this frame, and back.
struct Look {
    shift: Point,
    roll: f64,
    size: f64,
}

impl Look {
    fn new(frame: usize) -> Self {
        let t = frame as f64 / RATE;
        let wave = |size: f64, hertz: f64| size * (std::f64::consts::TAU * hertz * t).sin();
        Self {
            shift: Point::new(wave(16.0, 0.9), wave(11.0, 1.3)),
            roll: wave(0.03, 0.7),
            size: 1.0 + 0.05 * t,
        }
    }

    fn there(&self, at: Point) -> Point {
        let middle = Point::new(320.0, 240.0);
        middle + self.shift + (at - middle).rotated(self.roll) * self.size
    }

    fn back(&self, at: Point) -> Point {
        let middle = Point::new(320.0, 240.0);
        middle + ((at - middle - self.shift) * (1.0 / self.size)).rotated(-self.roll)
    }
}

fn wall(at: Point, ball: Point) -> f64 {
    if at.distance(ball) < 14.0 {
        return 225.0;
    }
    let is_on = |sign: &&Point| (at - **sign).x.abs().max((at - **sign).y.abs()) < 13.0;
    if let Some(sign) = SIGNS.iter().find(is_on) {
        let from = at - *sign;
        return if from.x * from.y > 0.0 { 30.0 } else { 190.0 };
    }
    if (RULE.0.x..RULE.1.x).contains(&at.x) && (at.y - RULE.0.y).abs() < 3.0 {
        return 30.0;
    }
    110.0
}

fn clip(folder: &Path) -> PathBuf {
    let path = folder.join("hand.mp4");
    let mut noise = Noise::new(4400);
    let mut picture = |frame: usize| {
        let (look, ball) = (Look::new(frame), ball(frame as f64 / RATE));
        let mut data = Vec::with_capacity(Yuv::byte_len(640, 480));
        for (y, x) in (0..480).flat_map(|y| (0..640).map(move |x| (y, x))) {
            let parts = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
            let light = parts.map(|(i, j)| {
                let at = look.back(Point::new(f64::from(x) + i, f64::from(y) + j));
                wall(at, ball)
            });
            let light = light.iter().sum::<f64>() / 4.0 + 1.5 * noise.gaussian();
            data.push(light.clamp(0.0, 255.0) as u8);
        }
        data.resize(Yuv::byte_len(640, 480), 128);
        Yuv::new(640, 480, data).unwrap()
    };
    let pictures: Vec<Yuv> = (0..FRAMES).map(&mut picture).collect();
    encode(&path, RATE, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
    path
}

/// A folder of its own that goes away again.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder = format!("tracker-moving-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // Windows refuses until the clip is let go, soon after the window has closed.
        let start = Instant::now();
        while std::fs::remove_dir_all(&self.0).is_err() && start.elapsed().as_secs() < 20 {
            sleep(Duration::from_millis(50));
        }
    }
}

/// The clip with a scale and a ball that was followed.
fn person_with_a_graph<'a>(folder: &Folder, size: Vec2) -> Person<'a> {
    let mut person = Person::at(size);
    person.drop_file(&clip(&folder.0));
    person.wait("the clip to open", |p| p.shows_video());
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    person.click_the_circle_at(ball(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
    person
}

fn take_tool(person: &mut Person<'_>) {
    person.click("Tools");
    person.type_text("handheld");
    person.press(Key::Enter);
    assert_eq!(person.session().in_hand(), Some(KEY));
    person.wait("the first picture", |p| p.window.state().is_up_to_date());
}

fn follow(person: &mut Person<'_>) {
    person.click("Follow them");
    person.wait("following", |p| {
        !p.session().is_working(KEY) && p.session().project().camera.is_some()
    });
}

/// How far the speeds are from the truth, in metres a second: the root of the mean square, and
/// the part of them that is inside its 95 % range.
fn speeds(session: &Session) -> (f64, f64) {
    speeds_from(session, 0)
}

/// The same with level as it was in the picture of this frame.
fn speeds_from(session: &Session, frame: usize) -> (f64, f64) {
    let roll = Look::new(frame).roll;
    let analysis = session.analysis();
    let (mut square, mut within, mut all) = (0.0, 0, 0);
    for row in &analysis.rows {
        // The picture has y down, so it turns the other way there.
        let truth = Point::new(1.1, 5.6 - G * row.video_time).rotated(-roll);
        let truth = [(Quantity::Vx, truth.x), (Quantity::Vy, truth.y)];
        for (quantity, truth) in truth {
            if let Some(found) = analysis.value(row, quantity) {
                square += (found.value - truth).powi(2);
                within += usize::from((found.value - truth).abs() <= 1.96 * found.sigma);
                all += 1;
            }
        }
    }
    assert!(all > 50, "{all} speeds");
    (
        (square / f64::from(all)).sqrt(),
        within as f64 / f64::from(all),
    )
}

#[test]
fn the_shake_goes_out_of_the_speeds() {
    let folder = Folder::new("shake");
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = person_with_a_graph(&folder, size);
        let (before, _) = speeds(person.session());
        let aim = person.session().aim();
        assert!(before > 0.2, "the shake shows: {before}");
        take_tool(&mut person);
        assert_eq!(person.session().frame(), 0);
        for sign in SIGNS {
            person.click_on_video(sign);
        }
        follow(&mut person);
        let (after, within) = speeds(person.session());
        person::tell(&format!(
            "SPEEDS {before:.3} then {after:.3}, {within:.3} at {size}"
        ));
        assert!(after < 0.03 && within >= 0.93, "{after} {within} at {size}");
        assert!(
            person
                .session()
                .warnings()
                .iter()
                .all(|told| !told.contains("not used"))
        );

        // One step to undo, and nothing of it stays.
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert!(person.session().project().camera.is_none());
        assert_eq!(speeds(person.session()).0, before);
        person.press_with(Modifiers::COMMAND, Key::Y);
        assert_eq!(speeds(person.session()).0, after);
        person.press(Key::Escape);
        assert_eq!(person.session().aim(), aim);
    }
}

/// No mouse at all.
#[test]
fn it_can_be_done_with_the_keyboard() {
    let folder = Folder::new("keys");
    for size in [SMALLEST, LAPTOP_AT_200, LAPTOP] {
        let mut person = person_with_a_graph(&folder, size);
        person.press_with(Modifiers::COMMAND, Key::T);
        person.type_text("camera moved");
        person.press(Key::Enter);
        person.wait("the first picture", |p| p.window.state().is_up_to_date());
        person.tab_to("Video. ");
        let mut from = Point::new(320.0, 240.0);
        for sign in &SIGNS[..2] {
            go_to(&mut person, from, *sign);
            person.press(Key::Enter);
            from = *sign;
        }
        person.tab_to("Remove Fixed point 2");
        person.press(Key::Enter);
        person.tab_to("Suggest some");
        person.press(Key::Enter);
        person.tab_to("Follow them");
        person.press(Key::Enter);
        person.wait("following", |p| p.session().project().camera.is_some());
        let points = &person.session().project().camera.as_ref().unwrap().points;
        assert!(points.len() >= 4, "{}", points.len());
        let (after, within) = speeds(person.session());
        assert!(after < 0.03 && within >= 0.93, "{after} {within} at {size}");

        person.tab_to("Remove Fixed point 1");
        let before = person
            .session()
            .project()
            .camera
            .as_ref()
            .unwrap()
            .points
            .len();
        person.press(Key::Enter);
        let left = person
            .session()
            .project()
            .camera
            .as_ref()
            .unwrap()
            .points
            .len();
        assert_eq!(left, before - 1);
        person.press(Key::Escape);
        assert_eq!(person.session().in_hand(), None);
    }
}

/// The program looks for signs, not for the ball that was followed.
#[test]
fn what_is_suggested_stands_still() {
    let folder = Folder::new("suggested");
    let mut person = person_with_a_graph(&folder, LAPTOP);
    take_tool(&mut person);
    person.click("Suggest some");
    person.look();
    follow(&mut person);
    let project = person.session().project();
    for point in &project.camera.as_ref().unwrap().points {
        let (start, mark) = point.marks.first_key_value().unwrap();
        let (end, last) = point.marks.last_key_value().unwrap();
        let on_wall = Look::new(*start).back(mark.pixel);
        let there = Look::new(*end).there(on_wall);
        assert!(there.distance(last.pixel) < 1.0, "{there:?} {last:?}");
    }
}

/// One of the points is on the ball.
#[test]
fn a_point_that_moves_is_named() {
    let folder = Folder::new("named");
    let mut person = person_with_a_graph(&folder, LAPTOP);
    take_tool(&mut person);
    for at in SIGNS.into_iter().chain([ball(0.0)]) {
        person.click_on_video(at);
    }
    follow(&mut person);
    assert!(person.sees("Not used, as it does not move with the others."));
    let (after, _) = speeds(person.session());
    assert!(after < 0.03, "{after}");
}

/// The line is drawn where the rule is now, and cannot be changed in a frame that it was not
/// drawn in.
#[test]
fn what_was_drawn_in_one_frame_goes_along() {
    let folder = Folder::new("along");
    let mut person = person_with_a_graph(&folder, LAPTOP);
    take_tool(&mut person);
    for sign in SIGNS {
        person.click_on_video(sign);
    }
    follow(&mut person);
    person.press(Key::Escape);
    for frame in [0, 20, 40] {
        let session = person.session();
        let ([a, b], is_own) = session.line_in(frame).unwrap();
        let look = Look::new(frame);
        let off = a
            .distance(look.there(RULE.0))
            .max(b.distance(look.there(RULE.1)));
        assert!(off < 2.0, "{off} in {frame}");
        assert_eq!(is_own, frame == 0);
        let (zero, [along, _], _) = session.axes_in(frame).unwrap();
        assert!(zero.distance(look.there(ball(0.0))) < 1.0, "{zero:?}");
        let level = Point::new(1.0, 0.0).rotated(look.roll);
        assert!((along - level).length() < 0.005, "{along:?} {level:?}");
    }

    // A length that is drawn again counts in the frame that it is drawn in.
    let before = speeds(person.session()).0;
    let desk = &mut person.window.state_mut().desk;
    let session = desk.session_mut().unwrap();
    session.show(30);
    let look = Look::new(30);
    session.draw_line(look.there(RULE.0), look.there(RULE.1));
    session.finish_line();
    session.show(10);
    session.length_text = "1".into();
    session.set_length();
    assert_eq!(session.project().camera.as_ref().unwrap().frame, 30);
    // Nobody set the axes, so level is that of the same frame.
    let (after, within) = speeds_from(session, 30);
    assert!(after < 0.03 && within >= 0.93, "{before} {after} {within}");
}

/// A line through the whole track goes through where its places are in the picture on show, and
/// the labels stay beside them.
#[test]
fn the_track_goes_along_with_the_picture() {
    let folder = Folder::new("track");
    let mut person = person_with_a_graph(&folder, LAPTOP);
    take_tool(&mut person);
    for sign in SIGNS {
        person.click_on_video(sign);
    }
    follow(&mut person);
    person.press(Key::Escape);
    // There are no labels while a click would mean something.
    person.click("Finish here");
    let session = person.window.state_mut().desk.session_mut().unwrap();
    let trail = Trail {
        reach: Reach::Whole,
        is_joined: true,
        labels: Some(Labels {
            what: Label::Frame,
            every: 10,
        }),
    };
    session.set_trails(vec![(session.chosen_object().number, trail)]);
    for frame in [5, 40] {
        let session = person.window.state_mut().desk.session_mut().unwrap();
        session.show(frame);
        person.wait("the picture", |p| p.window.state().is_up_to_date());
        person.look();
        let marks = person.session().object().marks.iter();
        let here = Look::new(frame);
        let places = marks.map(|(frame, mark)| {
            let on_wall = Look::new(*frame).back(mark.pixel);
            (*frame, person.on_screen(here.there(on_wall)))
        });
        let places: Vec<(usize, Pos2)> = places.collect();
        let is_near = |at: &Pos2| places.iter().any(|(_, place)| place.distance(*at) < 2.0);
        let shapes = &person.window.output().shapes;
        let is_track = |shape: &ClippedShape| match &shape.shape {
            Shape::Path(path) if !path.closed && path.points.len() == places.len() => {
                path.points.iter().all(is_near)
            }
            _ => false,
        };
        assert!(shapes.iter().any(is_track), "no line in {frame}");
        let mut labels = 0;
        for shape in shapes {
            let Shape::Text(text) = &shape.shape else {
                continue;
            };
            let is_label = text.galley.job.sections[0].format.font_id.size == 12.0;
            let of = text.galley.text().parse::<usize>().ok();
            let of = of.filter(|_| is_label);
            if let Some((_, at)) = places.iter().find(|(frame, _)| Some(*frame) == of) {
                labels += 1;
                let off = text.visual_bounding_rect().distance_to_pos(*at);
                assert!(off < 30.0, "{of:?} is {off} away in {frame}");
            }
        }
        assert!(labels >= 3, "{labels} labels in {frame}");
    }
}

/// Their numbers could be wrong in a clip where the picture moves, so there are none.
#[test]
fn tools_that_measure_on_the_picture_say_why_they_cannot() {
    let folder = Folder::new("others");
    let mut person = person_with_a_graph(&folder, LAPTOP);
    take_tool(&mut person);
    for sign in SIGNS {
        person.click_on_video(sign);
    }
    follow(&mut person);
    person.press(Key::Escape);
    let session = person.session();
    let mut told = Vec::new();
    for tool in tracker_app::tools::all() {
        let why = tool.why_not(session).unwrap_or_default();
        if why.contains("The camera moved in this clip") {
            told.push(tool.key());
        }
    }
    let on_the_picture = [
        "arrows",
        "brightness",
        "centre_of_mass",
        "circle",
        "collisions",
        "travelled",
        "forces",
        "gaps",
        "predict",
        "protractor",
        "relative",
        "tape",
        "turning",
    ];
    told.sort_unstable();
    let mut wanted = on_the_picture.to_vec();
    wanted.sort_unstable();
    assert_eq!(told, wanted);
}

/// Saved, closed and opened again, it is all there.
#[test]
fn it_is_in_the_saved_file() {
    let folder = Folder::new("saved");
    let mut person = person_with_a_graph(&folder, LAPTOP);
    take_tool(&mut person);
    for sign in SIGNS {
        person.click_on_video(sign);
    }
    follow(&mut person);
    let file = folder.0.join("hand.motion");
    person.press(Key::Escape);
    person.press_with(Modifiers::COMMAND, Key::S);
    let question = person.question();
    person.answer(question, &file);
    person.wait("saving", |p| !p.session().is_unsaved());
    let camera = person.session().project().camera.clone();
    let found = speeds(person.session());
    drop(person);

    let mut person = Person::at(LAPTOP);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().project().camera, camera);
    assert_eq!(speeds(person.session()), found);
}

/// Nothing is kept, and nothing is made up.
#[test]
fn what_cannot_be_followed_is_told() {
    let folder = Folder::new("plain");
    let mut person = person_with_a_graph(&folder, LAPTOP);
    take_tool(&mut person);
    let before = speeds(person.session());
    // Bare wall.
    person.click_on_video(Point::new(320.0, 100.0));
    person.click("Follow them");
    person.wait("the end", |p| !p.session().is_working(KEY));
    assert!(person.sees("One of them could not be followed, so it was not kept."));
    assert!(person.session().project().camera.is_none());
    assert_eq!(speeds(person.session()), before);

    // One point alone cannot tell a turn from a shift, so there is no result and it says so.
    person.click_on_video(SIGNS[0]);
    follow(&mut person);
    assert!(person.session().analysis().rows.is_empty() || person.session().problem().is_some());
    assert!(person.sees("Click another one, far from the first."));
    person.click("Remove Fixed point 1");
    assert!(person.session().project().camera.is_none());
    assert_eq!(speeds(person.session()), before);
}

#[test]
fn it_can_be_stopped() {
    let folder = Folder::new("stop");
    let mut person = person_with_a_graph(&folder, LAPTOP);
    take_tool(&mut person);
    for sign in SIGNS {
        person.click_on_video(sign);
    }
    person.click("Follow them");
    if person.sees("Stop following") {
        person.click("Stop following");
        assert!(person.session().project().camera.is_none());
        assert!(person.sees("Stopped, so nothing was kept."));
        // They wait to be followed again.
        assert!(person.sees("Fixed point 4, in frame 0"));
    }
}

/// What a word leads to is what Enter takes, so none may lead elsewhere than before.
#[test]
fn no_word_is_taken_from_another_tool() {
    // As the window has them.
    let mut tools = tracker_app::tools::all();
    tools.sort_by_key(|tool| tool.name());
    let texts = |name: bool| {
        let text = move |tool: &dyn Plugin| {
            let more = format!("{} {} {}", tool.name(), tool.search(), tool.about());
            let text = if name { tool.name().into() } else { more };
            text.to_lowercase()
        };
        let texts = tools.iter().map(|tool| (tool.key(), text(tool.as_ref())));
        texts.collect::<Vec<_>>()
    };
    let (names, all) = (texts(true), texts(false));
    let leads = |word: &str, without: &str| {
        let mut both = names.iter().chain(&all);
        let first = both.find(|(key, text)| *key != without && text.contains(word));
        first.map(|(key, _)| *key)
    };
    let (_, own) = all.iter().find(|(key, _)| *key == KEY).unwrap();
    // Nobody looks for "the", which is in the name.
    for word in own
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| w.len() > 2 && *w != "the")
    {
        let before = leads(word, KEY);
        assert_eq!(leads(word, ""), before.or(Some(KEY)), "{word}");
    }
    for word in ["handheld", "shaky", "tripod", "wobble", "camera moved"] {
        assert_eq!(leads(word, ""), Some(KEY), "{word}");
    }
}

/// The style belongs to the whole program, so to the next test on this thread too.
struct AsUsual;

impl Drop for AsUsual {
    fn drop(&mut self) {
        notation::set(Notation::default());
    }
}

#[test]
fn how_the_picture_went_is_told_in_the_chosen_angle_with_a_comma() {
    let _usual = AsUsual;
    let folder = Folder::new("notation");
    let mut person = person_with_a_graph(&folder, LAPTOP);
    take_tool(&mut person);
    for sign in SIGNS {
        person.click_on_video(sign);
    }
    follow(&mut person);
    person.press(Key::End);
    person.look();
    let after = |person: &Person<'_>, start: &str, end: &str| {
        let all = person.window.query_all_by(|_| true);
        let mut all = all.filter_map(|node| node.accesskit_node().value());
        let told = all.find(|text| text.contains("the picture went")).unwrap();
        let rest = told.split_once(start).unwrap_or_else(|| panic!("{told}")).1;
        let number = rest.split_once(end).unwrap_or_else(|| panic!("{told}")).0;
        (number.to_owned(), told)
    };
    let (usual, _) = after(&person, "turned ", "°");
    notation::set_style(Style::with(Decimal::Comma));
    let units = Units {
        angle: Some(Angle::Radians),
        ..Units::default()
    };
    let desk = &mut person.window.state_mut().desk;
    let session = desk.session_mut().unwrap();
    session.set_part(UNITS, "units", &units).unwrap();
    person.look();
    let (chosen, told) = after(&person, "turned ", " rad");
    let (usual, chosen): (f64, f64) = (
        usual.parse().unwrap(),
        chosen.replace(',', ".").parse().unwrap(),
    );
    // Each is rounded where it ends.
    assert!((usual.to_radians() - chosen).abs() < 2e-4, "{usual} {told}");
    assert!(!told.contains('°') && told.contains("look 1,"), "{told}");
}
