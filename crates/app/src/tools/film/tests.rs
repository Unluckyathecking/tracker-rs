//! Saving from the window, with everything but the system's dialog, and what may happen
//! to the file.

use super::model::{self, Choices, KEY};
use super::save::{CHOICE, Target};
use crate::model::{Session, Work, testing};
use crate::native::Native;
use crate::ui::{Window, theme};
use eframe::egui::{Event, Key, Modifiers, PointerButton, UiBuilder, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use std::fs;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::sleep;
use std::time::{Duration, Instant};
use tempfile::{TempDir, tempdir};
use tracker_core::demo;
use tracker_core::drawing::{Colour, Drawing, Figure, When};
use tracker_core::film::{Film, Shape};
use tracker_core::geom::Point;
use tracker_core::project::{Clip, ClipRange, Mark, Project, TrackedObject};
use tracker_core::synth::Scene;
use tracker_core::trail::{Reach, Trail};
use tracker_core::video::{Codec, Video, encode};

const LAPTOP_AT_200: Vec2 = vec2(683.0, 384.0);
const SMALLEST: Vec2 = vec2(480.0, 320.0);

const PART: ClipRange = ClipRange {
    start: 5,
    end: 20,
    step: NonZeroUsize::MIN,
};

/// A clip of a throw and a project in which the ball has been marked.
struct Files {
    folder: TempDir,
    video: Video,
    project: Project,
}

impl Files {
    fn new(range: Option<ClipRange>) -> Self {
        Self::of(range, |clip| demo::write(clip).unwrap())
    }

    /// One that takes long enough to save that much can happen meanwhile.
    fn long() -> Self {
        Self::of(None, |clip| {
            let picture = Scene::default().render(demo::pose(0), 0);
            let codec = Codec::Mpeg4 { quality: 3 };
            encode(clip, 60.0, codec, None, vec![picture; 1200]).unwrap();
        })
    }

    fn of(range: Option<ClipRange>, make: impl Fn(&Path)) -> Self {
        let folder = tempdir().unwrap();
        let clip = folder.path().join("throw.mp4");
        make(&clip);
        let video = Video::open(&clip).unwrap();
        let mut project = Project::new(Clip::of(&video));
        project.objects = vec![TrackedObject::new("Ball")];
        project.range = range;
        for frame in 0..demo::FRAMES {
            let time = demo::time(frame);
            let mark = Mark::by_hand(video.time(frame), demo::pixel(time), 14.0);
            project.put(0, frame, mark);
        }
        project.save(&folder.path().join("throw.motion")).unwrap();
        Self {
            folder,
            video,
            project,
        }
    }

    fn at(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// What is in the folder besides the clip and the project.
    fn others(&self) -> Vec<String> {
        let names = fs::read_dir(self.folder.path()).unwrap();
        let names = names.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        let mut names: Vec<_> = names.filter(|name| !name.starts_with("throw.")).collect();
        names.sort();
        names
    }

    fn film(&self) -> Film {
        Film {
            project: self.project.clone(),
            range: ClipRange {
                start: 0,
                end: 9,
                step: NonZeroUsize::MIN,
            },
            tracks: Vec::new(),
            ring: [255; 3],
            axes: false,
            words: false,
            drawings: Vec::new(),
        }
    }

    fn save(&self, target: &Target) -> Result<Vec<String>, String> {
        target.save(&self.film(), &self.video, &|| true, &AtomicUsize::new(0))
    }
}

struct Person(Harness<'static, Window>);

impl Person {
    /// At the window with the clip open and the tool in hand.
    fn new(files: &Files, size: Vec2) -> Self {
        let window = Harness::builder()
            .with_size(size)
            .with_step_dt(0.25)
            .with_context_setup(theme::apply)
            .build_ui_state(
                |ui, window: &mut Window| {
                    window.exchange(ui.ctx());
                    let all = ui.ctx().content_rect();
                    ui.set_clip_rect(all);
                    window.ui(&mut ui.new_child(UiBuilder::new().max_rect(all)));
                },
                Window::with_tools(Box::new(Native::new(Arc::new(|| {}))), crate::tools::all),
            );
        let mut person = Self(window);
        let project = files.at("throw.motion");
        person.0.state_mut().desk.open_file(project);
        person.wait("the clip", |p| p.0.state().is_showing_picture());
        person.session_mut().pick_up(KEY);
        person.0.run_steps(4);
        person
    }

    fn session(&self) -> &Session {
        self.0.state().desk.session().unwrap()
    }

    fn session_mut(&mut self) -> &mut Session {
        self.0.state_mut().desk.session_mut().unwrap()
    }

    fn wait(&mut self, what: &str, until: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !until(self) {
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "no {what}: {:?}",
                self.0.state().desk.problem
            );
            sleep(Duration::from_millis(5));
            self.0.step();
        }
        self.0.run_steps(2);
    }

    fn sees(&self, text: &str) -> bool {
        self.0.query_all_by_label_contains(text).next().is_some()
    }

    fn click(&mut self, name: &str) {
        self.0.get_by_label(name).scroll_to_me();
        self.0.run_steps(2);
        let button = self.0.get_by_label(name);
        assert!(!button.accesskit_node().is_disabled(), "{name}");
        let window = self.0.ctx.content_rect();
        assert!(window.contains_rect(button.rect()), "{name} is cut off");
        button.click();
        self.0.run_steps(2);
    }

    fn save_to(&mut self, path: PathBuf) {
        CHOICE.set(Some(path));
        self.click("Save the video…");
    }

    /// The first pictures have been written, and there are many to come.
    fn is_under_way(&mut self) {
        self.wait("pictures", |p| p.is_saving() && !p.sees("0 of 1200"));
    }

    fn is_saving(&self) -> bool {
        self.session().is_working(KEY)
    }
}

#[test]
fn the_part_in_use_or_all_of_it_is_saved() {
    let files = Files::new(Some(PART));
    for size in [LAPTOP_AT_200, SMALLEST] {
        let mut person = Person::new(&files, size);
        let before = person.session().revision();
        for (choice, name, start, count) in [
            ("Only the part in use (frames 5 to 20)", "part.mp4", 5, 16),
            ("All of the clip", "all.mp4", 0, demo::FRAMES),
        ] {
            person.click(choice);
            person.save_to(files.at(name));
            person.wait("a video", |p| p.sees(&format!("Saved {name}.")));
            let saved = Video::open(&files.at(name)).unwrap();
            assert_eq!(saved.frame_count(), count);
            for n in 0..count {
                let time = files.video.time(start + n) - files.video.time(start);
                assert!((saved.time(n) - time).abs() < 5e-5, "{n}");
            }
        }
        // It is no change to the work.
        assert_eq!(person.session().revision(), before);
        assert_eq!(files.others(), ["all.mp4", "part.mp4"]);
        fs::remove_file(files.at("all.mp4")).unwrap();
        fs::remove_file(files.at("part.mp4")).unwrap();
    }
}

/// Other tools read the clip too, and only one can have it.
#[test]
fn drawing_a_region_to_be_read_does_not_throw_away_half_a_video() {
    let files = Files::long();
    let mut person = Person::new(&files, LAPTOP_AT_200);
    person.save_to(files.at("new.mp4"));
    person.is_under_way();
    person.session_mut().pick_up("brightness");
    person.0.run_steps(2);
    person.click("Rectangle");
    let video = person.0.get_by_label_contains("Video. ").rect().center();
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let to = video + vec2(40.0, 40.0);
    for event in [
        Event::PointerMoved(video),
        button(video, true),
        Event::PointerMoved(video + vec2(20.0, 20.0)),
        Event::PointerMoved(to),
        button(to, false),
    ] {
        person.0.event(event);
        person.0.step();
    }
    person.0.run_steps(8);
    assert!(person.is_saving(), "it was over too soon to tell, or lost");
    assert!(person.sees("Reading waits, as another tool is still working on the clip."));
    person.wait("the reading", |p| p.session().is_working("brightness"));
    assert_eq!(files.others(), ["new.mp4"]);
    assert_eq!(
        Video::open(&files.at("new.mp4")).unwrap().frame_count(),
        1200
    );
    person.wait("all of it", |p| !p.session().has_work());
    assert!(!person.sees("Read every frame") && !person.sees("another tool"));
}

#[test]
fn it_can_be_saved_with_the_keyboard_and_called_off_in_the_dialog() {
    let files = Files::new(None);
    let mut person = Person::new(&files, LAPTOP_AT_200);
    let press = |person: &mut Person| {
        let is_here = |p: &Person| {
            p.0.get_by_label("Save the video…")
                .accesskit_node()
                .is_focused()
        };
        for _ in 0..60 {
            if is_here(person) {
                break;
            }
            person.0.key_press(Key::Tab);
            person.0.run_steps(2);
        }
        assert!(is_here(person), "the keyboard never got there");
        person.0.key_press(Key::Enter);
        person.0.run_steps(4);
    };
    // Nothing chosen in the dialog.
    press(&mut person);
    assert!(!person.is_saving() && files.others().is_empty());
    CHOICE.set(Some(files.at("keys.mp4")));
    press(&mut person);
    person.wait("a video", |p| p.sees("Saved keys.mp4."));
}

#[test]
fn the_window_can_be_used_meanwhile_and_cancelling_leaves_nothing() {
    let files = Files::long();
    let mut person = Person::new(&files, LAPTOP_AT_200);
    fs::write(files.at("old.mp4"), "mine").unwrap();
    for name in ["new.mp4", "old.mp4"] {
        person.save_to(files.at(name));
        person.is_under_way();
        assert!(person.sees(&format!("Saving {name}")));
        // Other pictures still come.
        let frame = person.session().frame() + 300;
        person.session_mut().show(frame);
        person.wait("a picture", |p| p.0.state().is_up_to_date());
        assert!(person.is_saving(), "it was over too soon to tell");
        // Nothing has the name before it is whole.
        assert!(!files.at("new.mp4").exists());
        person.click("Cancel saving");
        assert!(!person.is_saving() && person.sees("Cancelled. Nothing was saved."));
        person.wait("its end", |_| files.others() == ["old.mp4"]);
        assert_eq!(fs::read(files.at("old.mp4")).unwrap(), b"mine");
    }
    // It can be done again after that.
    person.save_to(files.at("new.mp4"));
    person.is_under_way();
}

#[test]
fn it_goes_on_when_the_tool_is_left() {
    let files = Files::long();
    let mut person = Person::new(&files, LAPTOP_AT_200);
    person.save_to(files.at("new.mp4"));
    person.is_under_way();
    person.session_mut().put_away();
    person.0.run_steps(2);
    assert!(person.is_saving() && !person.sees("Cancel saving"));
    person.wait("its end", |p| !p.is_saving());
    assert_eq!(files.others(), ["new.mp4"]);
    person.session_mut().pick_up(KEY);
    person.0.run_steps(4);
    assert!(person.sees("Saved new.mp4."));
}

#[test]
fn closing_the_window_or_other_work_stops_it() {
    let files = Files::long();
    let mut person = Person::new(&files, LAPTOP_AT_200);
    person.save_to(files.at("new.mp4"));
    person.is_under_way();
    person
        .session_mut()
        .start_work(Work::new("lamp", |_, _| Ok(())));
    person.0.run_steps(4);
    assert!(person.sees("Not saved: another tool needed the clip."));
    person.wait("its end", |_| files.others().is_empty());

    person.save_to(files.at("new.mp4"));
    person.is_under_way();
    drop(person);
    assert_eq!(files.others(), Vec::<String>::new());
}

#[test]
fn a_file_is_replaced_only_if_the_dialog_has_asked() {
    let files = Files::new(None);
    let old = files.at("old.mp4");
    fs::write(&old, "mine").unwrap();
    // The dialog has not asked about this one, as the ending was left out.
    let why = Target::new(files.at("old")).unwrap_err();
    assert!(why.contains("already a file called old.mp4"), "{why}");
    let without = Target::new(files.at("fall 1.5 m")).unwrap();
    assert_eq!(without.name(), "fall 1.5 m.mp4");

    // It came after the dialog.
    let late = Target::new(files.at("late.MP4")).unwrap();
    fs::write(files.at("late.MP4"), "mine").unwrap();
    let why = files.save(&late).unwrap_err();
    assert!(why.contains("already a file called late.MP4"), "{why}");
    // It came while the video was being written.
    let later = Target::new(files.at("later.mp4")).unwrap();
    let has_come = |drawn: &AtomicUsize| {
        if drawn.load(Ordering::Relaxed) > 0 && !files.at("later.mp4").exists() {
            fs::write(files.at("later.mp4"), "mine").unwrap();
        }
        true
    };
    let drawn = AtomicUsize::new(0);
    let film = files.film();
    let why = later.save(&film, &files.video, &|| has_come(&drawn), &drawn);
    let why = why.unwrap_err();
    assert!(why.contains("already a file called later.mp4"), "{why}");
    for name in ["old.mp4", "late.MP4", "later.mp4"] {
        assert_eq!(fs::read(files.at(name)).unwrap(), b"mine", "{name}");
    }
    // Here it has asked.
    let agreed = Target::new(old.clone()).unwrap();
    assert_eq!(files.save(&agreed), Ok(Vec::new()));
    assert_eq!(Video::open(&old).unwrap().frame_count(), 10);
    assert_eq!(files.others(), ["late.MP4", "later.mp4", "old.mp4"]);
}

#[test]
fn what_cannot_be_saved_is_told_and_nothing_is_left() {
    let files = Files::new(None);
    let refused = |target: Target, words: &str| {
        let why = files.save(&target).unwrap_err();
        assert!(
            why.starts_with("Not saved: ") && why.contains(words),
            "{why}"
        );
    };
    let clip = fs::read(&files.video.path).unwrap();
    refused(
        Target::new(files.at("throw.mp4")).unwrap(),
        "the clip itself",
    );
    let around = files.folder.path().join(".").join("throw.mp4");
    refused(Target::new(around).unwrap(), "the clip itself");
    // A clip out of another file is in a folder of the program, and the project beside
    // this copy needs it.
    let copy = files.at("copy.mp4");
    fs::write(&copy, &clip).unwrap();
    refused(Target::new(copy.clone()).unwrap(), "the clip itself");
    assert_eq!(fs::read(&copy).unwrap(), clip);
    fs::remove_file(copy).unwrap();
    assert_eq!(fs::read(&files.video.path).unwrap(), clip);
    refused(Target::new(files.at("none/new.mp4")).unwrap(), "");

    let locked = files.at("locked.mp4");
    fs::write(&locked, "mine").unwrap();
    let mut permissions = fs::metadata(&locked).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&locked, permissions.clone()).unwrap();
    refused(Target::new(locked.clone()).unwrap(), "read-only");
    assert_eq!(files.others(), ["locked.mp4"]);
    // Windows would not remove it otherwise.
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(&locked, permissions).unwrap();

    // The clip has gone since it was opened.
    fs::remove_file(&files.video.path).unwrap();
    refused(Target::new(files.at("new.mp4")).unwrap(), "");
    assert_eq!(files.others(), ["locked.mp4"]);
}

/// With the names, colours and shapes that the video in the window has.
#[test]
fn it_draws_what_the_window_shows() {
    let mut opened = testing::opened();
    let mark = Mark::by_hand(0.0, testing::place(0), 12.0);
    for name in ["Ball", "Ball", "Unused"] {
        opened.project.objects.push(TrackedObject::new(name));
    }
    assert!(model::why_not(&Session::new(opened.clone())).is_some());
    // A clip that is only explained can be saved as well.
    let mut explained = Session::new(opened.clone());
    let ends = [Point::new(1.0, 2.0), Point::new(30.0, 40.0)];
    let drawing = Drawing {
        number: 1,
        figure: Figure::Arrow { ends },
        colour: Colour::Pink,
        when: When::WholeClip,
    };
    explained.set_drawings(vec![drawing.clone()]);
    assert_eq!(model::why_not(&explained), None);
    let film = model::film(&explained, Choices::default(), |_| [0; 3], [9; 3]);
    assert_eq!((film.tracks.len(), film.drawings), (0, vec![drawing]));
    for object in &mut opened.project.objects[..2] {
        object.marks.insert(0, mark);
    }
    let session = Session::new(opened);
    assert_eq!(
        (model::why_not(&session), model::part(&session)),
        (None, None)
    );
    let film = model::film(&session, Choices::default(), |look| [look as u8; 3], [9; 3]);
    assert_eq!(film.frames(), testing::FRAMES);
    let mut tracks = film.tracks;
    tracks.sort_by_key(|track| track.object);
    let tracks: Vec<_> = tracks
        .iter()
        .map(|t| (t.object, &t.name[..], t.colour, t.shape))
        .collect();
    let listed = session.objects();
    assert_ne!(listed[0].name, listed[1].name);
    let expected = [
        (0, &listed[0].name[..], [0; 3], Shape::Circle),
        (1, &listed[1].name[..], [1; 3], Shape::Diamond),
    ];
    assert_eq!(tracks, expected);
    assert_eq!(model::file_name(&session), "clip with track.mp4");
}

/// Without a choice it stays as it always was, and is not that of the window.
#[test]
fn it_draws_as_much_of_a_track_as_was_chosen() {
    let mut opened = testing::opened();
    let mark = Mark::by_hand(0.0, testing::place(0), 12.0);
    let mut ball = TrackedObject::new("Ball");
    ball.marks.insert(0, mark);
    opened.project.objects.push(ball);
    let mut session = Session::new(opened);
    let trail = |session: &Session| {
        let film = model::film(session, Choices::default(), |_| [0; 3], [9; 3]);
        film.tracks[0].trail
    };
    assert_eq!(trail(&session), None);
    let chosen = Trail {
        reach: Reach::Last(3),
        is_joined: true,
        labels: None,
    };
    let number = session.objects()[0].number;
    session.set_trails(vec![(number, chosen)]);
    assert_eq!(trail(&session), Some(chosen));
}
