//! A person with numbered pictures instead of a video.

#[allow(dead_code, reason = "not every test needs all that a person can do")]
mod person;

use eframe::egui::{Key, Modifiers, Vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use person::{LAPTOP, LAPTOP_AT_200, Person, SMALLEST};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use tracker_app::model::Request;
use tracker_app::native::{Question, RULE};
use tracker_core::demo;
use tracker_core::image::Yuv;
use tracker_core::synth::{Pose, Scene};

const SIZES: [Vec2; 3] = [SMALLEST, LAPTOP_AT_200, LAPTOP];
/// Seconds between the pictures of [`throw`].
const EVERY: f64 = 0.05;

/// The throw of the sample.
fn picture(i: usize) -> Yuv {
    let t = i as f64 * EVERY;
    let (centre, angle) = (demo::pixel(t), 5.0 * t);
    Scene::default().render(Pose { centre, angle }, i as u64)
}

/// As a grey BMP, which is stored from the bottom.
fn write(path: &Path, picture: &Yuv, (width, height): (usize, usize)) {
    let row = (3 * width).next_multiple_of(4);
    let bytes = (row * height) as u32;
    let (w, h) = (width as u32, height as u32);
    let mut file = b"BM".to_vec();
    let head = [54 + bytes, 0, 54, 40, w, h, 0x18_0001, 0, bytes, 0, 0, 0, 0];
    file.extend(head.iter().flat_map(|number| number.to_le_bytes()));
    for y in (0..height).rev() {
        let line = &picture.data[y * picture.width..][..width];
        let mut line: Vec<u8> = line.iter().flat_map(|grey| [*grey; 3]).collect();
        line.resize(row, 0);
        file.extend(line);
    }
    fs::write(path, file).unwrap();
}

const PICTURES: usize = 12;

fn name(i: usize) -> String {
    format!("бросок 100% é {}.bmp", i + 1)
}

/// Pictures 1 to 12 of a throw in a folder, but not those left out.
fn throw(folder: &Path, left_out: &[usize]) -> PathBuf {
    let folder = folder.join("the throw 球 %d é");
    fs::create_dir(&folder).unwrap();
    for i in (0..PICTURES).filter(|i| !left_out.contains(&(i + 1))) {
        let picture = picture(i);
        write(
            &folder.join(name(i)),
            &picture,
            (picture.width, picture.height),
        );
    }
    folder
}

fn open(person: &mut Person<'_>, path: &Path) {
    person.drop_file(path);
    person.wait("the pictures to open", |p| p.shows_video());
}

fn offered(person: &mut Person<'_>, paths: &[PathBuf]) {
    person.drop_files(paths);
    person.wait("the pictures to be offered", |p| {
        p.window.state().desk.pictures_offered().is_some()
    });
}

/// Give the length and click the ball.
fn track(person: &mut Person<'_>) {
    person.drag_on_video(RULE.0, RULE.1);
    person.type_text("1");
    person.press(Key::Enter);
    person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to end", |p| p.is_tracked());
}

/// Beside the tape, or under the words in place of the graph.
fn set_times(person: &mut Person<'_>) {
    let button = person.window.get_all_by_label("Set the times…").next();
    let rect = button.unwrap().rect();
    let all = person.window.ctx.content_rect();
    assert!(all.contains_rect(rect), "it is cut off: {rect:?}");
    person.click_at(rect.center());
}

fn acceleration(person: &Person<'_>) -> f64 {
    let rows = &person.session().analysis().rows;
    let middle = rows[rows.len() / 2].state;
    middle.acceleration.expect("it has one").y.value
}

/// Nothing that rests on a time is on show, and none can be saved.
fn shows_no_time(person: &mut Person<'_>) {
    assert!(person.session().analysis().rows.is_empty());
    assert!(!person.sees(" m/s"));
    for words in ["Here is your graph", "No point"] {
        assert!(!person.sees(words), "{words}");
    }
    assert!(person.window.query_by_label("Parabola").is_none());
    person.click("Menu");
    let table = person.window.get_by_label("Save table for a spreadsheet…");
    assert!(table.accesskit_node().is_disabled());
    person.press(Key::Escape);
}

#[test]
fn pictures_have_no_graph_until_their_times_are_typed() {
    for size in SIZES {
        let folder = TempDir::new().unwrap();
        let pictures = throw(folder.path(), &[]);
        let mut person = Person::at(size);
        open(&mut person, &pictures);
        assert_eq!(person.session().clip.last(), PICTURES - 1);
        track(&mut person);
        shows_no_time(&mut person);
        assert!(person.session().problem().is_some());

        set_times(&mut person);
        person.type_text("0,05");
        person.press(Key::Enter);
        person.look();
        assert_eq!(person.session().project().filmed_at, Some(20.0));
        let g = acceleration(&person);
        assert!((g + demo::G).abs() < 1.0, "{g} at {size}");
        // Undone like anything else, and then nothing is left of the times.
        person.press_with(Modifiers::COMMAND, Key::Z);
        assert_eq!(person.session().project().filmed_at, None);
        shows_no_time(&mut person);
    }
}

#[test]
fn the_times_can_be_typed_as_pictures_a_second_with_keys_alone() {
    for size in SIZES {
        let folder = TempDir::new().unwrap();
        let pictures = throw(folder.path(), &[]);
        let mut person = Person::at(size);
        open(&mut person, &pictures);
        person.tab_to("Set the times…");
        person.press(Key::Enter);
        person.press(Key::Tab);
        person.type_text("1,000");
        person.press(Key::Enter);
        // That may be a thousand or one.
        assert!(person.sees("two things"), "at {size}");
        assert_eq!(person.session().project().filmed_at, None);
        person.press_with(Modifiers::COMMAND, Key::A);
        person.type_text("20");
        person.press(Key::Enter);
        assert_eq!(person.session().project().filmed_at, Some(20.0));
        person.find("20/s");
        // Escape leaves them as they are.
        person.click("20/s");
        person.type_text("3");
        person.press(Key::Escape);
        assert_eq!(person.session().project().filmed_at, Some(20.0));
    }
}

#[test]
fn one_picture_offers_all_of_its_run_and_says_what_is_missing() {
    for size in SIZES {
        let folder = TempDir::new().unwrap();
        let pictures = throw(folder.path(), &[4, 5, 9]);
        let one = pictures.join(name(1));
        let mut person = Person::at(size);
        offered(&mut person, std::slice::from_ref(&one));
        assert!(person.sees("9 pictures"));
        assert!(person.sees("4 to 5, 9") || person.sees("4, 5, 9"));
        person.find("Only this picture");
        person.find("Cancel");
        person.click("Open all 9");
        person.wait("the pictures to open", |p| p.shows_video());
        let session = person.session();
        assert_eq!(session.clip.last(), 8);
        // By number, and with room for the missing ones.
        assert!(session.clip.name.ends_with(" 1.bmp"));
        let steps = session.clip.time(3) / session.clip.time(1);
        assert!((steps - 5.0).abs() < 1e-9, "{steps}");

        // Cancel leaves what is open.
        offered(&mut person, &[one]);
        person.press(Key::Escape);
        assert!(person.window.state().desk.pictures_offered().is_none());
        assert_eq!(person.session().clip.last(), 8);
    }
}

#[test]
fn some_of_a_run_can_be_opened_without_the_rest() {
    let folder = TempDir::new().unwrap();
    let pictures = throw(folder.path(), &[]);
    let some: Vec<PathBuf> = [9, 1, 10].map(|i| pictures.join(name(i))).to_vec();
    let mut person = Person::at(SMALLEST);
    offered(&mut person, &some);
    person.find("Open all 12");
    person.click("Only the 3 chosen");
    person.wait("the pictures to open", |p| p.shows_video());
    assert_eq!(person.session().clip.last(), 2);
    assert!(person.session().clip.name.ends_with(" 2.bmp"));
}

#[test]
fn a_single_picture_measures_lengths_and_shows_no_time() {
    for size in SIZES {
        let folder = TempDir::new().unwrap();
        let pictures = throw(folder.path(), &[]);
        let alone = folder.path().join("alone.bmp");
        fs::copy(pictures.join(name(0)), &alone).unwrap();
        let mut person = Person::at(size);
        open(&mut person, &alone);
        person.drag_on_video(RULE.0, RULE.1);
        person.type_text("1");
        person.press(Key::Enter);
        assert!(person.window.query_by_label("Set the times…").is_none());
        assert!(person.window.query_by_label("Track it").is_none());
        person.click("Tools");
        person.type_text("ruler");
        person.press(Key::Enter);
        person.drag_on_video(RULE.0, RULE.1);
        person.find("Delete Tape 1");
        assert!(person.sees("1.0"), "no length at {size}");
        shows_no_time(&mut person);
    }
}

#[test]
fn pictures_of_two_sizes_are_refused_in_words() {
    for size in SIZES {
        let folder = TempDir::new().unwrap();
        let pictures = throw(folder.path(), &[]);
        write(&pictures.join(name(6)), &picture(6), (320, 200));
        let mut person = Person::at(size);
        offered(&mut person, &[pictures.join(name(0))]);
        assert!(person.sees("cannot be opened together"));
        assert!(person.sees("320"));
        let all = person.window.get_by_label("Open all 12");
        assert!(all.accesskit_node().is_disabled());
        person.click("Only this picture");
        person.wait("the picture to open", |p| p.shows_video());
        assert_eq!(person.session().clip.last(), 0);
    }
}

#[test]
fn a_folder_with_two_runs_asks_which() {
    let folder = TempDir::new().unwrap();
    let pictures = throw(folder.path(), &[]);
    for i in 0..3 {
        let picture = picture(i);
        write(
            &pictures.join(format!("other_{i:03}.bmp")),
            &picture,
            (320, 200),
        );
    }
    fs::write(pictures.join("photo.HEIC"), "not read").unwrap();
    let mut person = Person::at(SMALLEST);
    offered(&mut person, &[pictures]);
    assert!(person.sees("HEIC"));
    person.find("Open all 12");
    person.click("Open all 3");
    person.wait("the pictures to open", |p| p.shows_video());
    assert_eq!(person.session().clip.last(), 2);
}

#[test]
fn a_damaged_picture_is_told_and_leaves_its_place_empty() {
    let folder = TempDir::new().unwrap();
    let pictures = throw(folder.path(), &[]);
    let bad = pictures.join(name(5));
    fs::write(&bad, "not a picture").unwrap();
    let mut person = Person::at(LAPTOP_AT_200);
    offered(&mut person, std::slice::from_ref(&bad));
    assert!(person.sees("Cannot be read"));
    person.click("Open all 12");
    person.wait("the pictures to open", |p| p.shows_video());
    assert_eq!(person.session().clip.last(), 11);

    // And with nothing else there it does not open at all.
    let alone = folder.path().join("alone.jpg");
    fs::rename(bad, &alone).unwrap();
    let mut person = Person::at(SMALLEST);
    offered(&mut person, &[alone]);
    assert!(person.sees("Cannot be read"));
}

#[test]
fn a_project_finds_its_pictures_again_after_moving() {
    let folder = TempDir::new().unwrap();
    let pictures = throw(folder.path(), &[4]);
    let mut person = Person::at(LAPTOP_AT_200);
    offered(&mut person, &[pictures.join(name(0))]);
    person.click("Open all 11");
    person.wait("the pictures to open", |p| p.shows_video());
    track(&mut person);
    set_times(&mut person);
    person.type_text("0.05");
    person.press(Key::Enter);
    let before = acceleration(&person);
    person.press_with(Modifiers::COMMAND, Key::S);
    let question = person.question();
    let file = pictures.join("throw.motion");
    person.answer(question, &file);
    person.wait("the save", |p| !p.session().is_unsaved());

    // The whole folder goes somewhere else.
    let moved = folder.path().join("moved");
    fs::rename(&pictures, &moved).unwrap();
    let mut person = Person::at(LAPTOP_AT_200);
    person.drop_file(&moved.join("throw.motion"));
    person.wait("the project to open", |p| p.shows_video());
    assert_eq!(person.session().project().filmed_at, Some(20.0));
    assert!((acceleration(&person) - before).abs() < 1e-9);

    // Only the project goes somewhere else, so it asks, and any picture will do.
    let elsewhere = folder.path().join("throw.motion");
    fs::copy(moved.join("throw.motion"), &elsewhere).unwrap();
    for shown in [moved.join(name(7)), moved.clone()] {
        let mut person = Person::at(SMALLEST);
        person.drop_file(&elsewhere);
        person.wait("the question", |p| {
            p.window.state().desk.missing().is_some()
        });
        assert!(person.sees("numbered pictures"));
        person.click("Find a picture");
        let question = person.question();
        person.answer(question, &shown);
        person.wait("the project to open", |p| p.shows_video());
        assert!((acceleration(&person) - before).abs() < 1e-9);
    }
    // One of them is gone.
    fs::remove_file(moved.join(name(7))).unwrap();
    let mut person = Person::at(SMALLEST);
    person.drop_file(&moved.join("throw.motion"));
    person.wait("the question", |p| {
        p.window.state().desk.missing().is_some()
    });
    assert!(person.sees("Missing: 8."));
    for size in SIZES {
        let mut person = Person::at(size);
        person.drop_file(&moved.join("throw.motion"));
        person.wait("the question", |p| {
            p.window.state().desk.missing().is_some()
        });
        // It can do without. The points are all there still.
        person.click("Open without them");
        person.wait("the project to open", |p| p.shows_video());
        assert!((acceleration(&person) - before).abs() < 1e-9);
        assert_eq!(person.session().clip.last(), 10);
    }
    // With none of them left there is nothing to open.
    let mut person = Person::at(SMALLEST);
    let alone = folder.path().join("alone");
    fs::create_dir(&alone).unwrap();
    fs::copy(&elsewhere, alone.join("throw.motion")).unwrap();
    person.drop_file(&alone.join("throw.motion"));
    person.wait("the question", |p| {
        p.window.state().desk.missing().is_some()
    });
    let without = person.window.query_by_label("Open without them");
    assert!(without.is_none());
}

/// With every second picture chosen, the time that the camera took between two pictures
/// would give twice the speed.
#[test]
fn every_second_picture_is_told_before_and_when_the_times_are_typed() {
    for size in SIZES {
        let folder = TempDir::new().unwrap();
        let pictures = throw(folder.path(), &[]);
        let some: Vec<PathBuf> = (0..5).map(|i| pictures.join(name(2 * i))).collect();
        let mut person = Person::at(size);
        offered(&mut person, &some);
        assert!(person.sees("steps of 2"), "at {size}");
        person.click("Only the 5 chosen");
        person.wait("the pictures to open", |p| p.shows_video());
        set_times(&mut person);
        assert!(person.sees("Time from picture 1 to 3"), "at {size}");
        assert!(person.sees("steps of 2 pictures"), "at {size}");
        person.type_text("0.1");
        person.press(Key::Enter);
        let clip = &person.session();
        assert_eq!(clip.project().filmed_at, Some(10.0));
    }
}

#[test]
fn trials_in_one_folder_are_asked_about() {
    for size in SIZES {
        let folder = TempDir::new().unwrap();
        for trial in 1..=5 {
            for i in 1..=4 {
                let path = folder.path().join(format!("trial{trial}_{i}.bmp"));
                write(&path, &picture(i), (320, 200));
            }
        }
        let mut person = Person::at(size);
        offered(&mut person, &[folder.path().join("trial1_2.bmp")]);
        assert!(person.sees("“trial1_1.bmp” to “trial1_4.bmp”"));
        assert!(person.sees("“trial1_2.bmp” to “trial5_2.bmp”"));
        person.click("Open all 4");
        person.wait("the pictures to open", |p| p.shows_video());
        assert_eq!(person.session().clip.last(), 3);
    }
}

/// The dialogs of the system give several files, and a folder.
#[test]
fn the_menu_asks_for_a_folder() {
    let folder = TempDir::new().unwrap();
    let pictures = throw(folder.path(), &[]);
    for size in SIZES {
        let mut person = Person::at(size);
        person.click("Menu");
        person.find("About Open Physics Tracker");
        person.click("Open a folder…");
        let desk = &mut person.window.state_mut().desk;
        let asked = desk.take_requests();
        assert_eq!(asked, [Request::AskForFolder]);
        Question::new(asked[0], desk).answer(desk, [pictures.clone()]);
        person.wait("the pictures to open", |p| p.shows_video());
        assert_eq!(person.session().clip.last(), PICTURES - 1);
    }
}

/// The next run of an experiment may be pictures too. Its times are its own.
#[test]
fn another_run_of_pictures_has_to_be_given_its_times() {
    let folder = TempDir::new().unwrap();
    let pictures = throw(folder.path(), &[]);
    let mut person = Person::at(LAPTOP);
    open(&mut person, &pictures);
    track(&mut person);
    set_times(&mut person);
    person.type_text("0.05");
    person.press(Key::Enter);
    person.press_with(Modifiers::COMMAND, Key::S);
    let question = person.question();
    person.answer(question, &folder.path().join("first.motion"));
    person.wait("the save", |p| !p.session().is_unsaved());
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut()
        .unwrap()
        .ask_for_another("numbered", &1)
        .unwrap();
    person.look();
    let desk = &mut person.window.state_mut().desk;
    let asked = desk.take_requests();
    Question::new(asked[0], desk).answer(desk, [pictures]);
    person.wait("the next run", |p| {
        p.shows_video() && p.session().object().marks.is_empty()
    });
    assert_eq!(person.session().project().filmed_at, None);
}
