//! The engine with real files and a real ffmpeg.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tracker_app::model::{Engine, Job, News, NoVideo, Opened, Picture, TableToSave, Version};
use tracker_app::native::Native;
use tracker_core::demo;
use tracker_core::export::{FORMATS, Origin};
use tracker_core::follow::Circle;
use tracker_core::image::Yuv;
use tracker_core::project::Project;
use tracker_core::synth::Scene;
use tracker_core::table::{Column, Table};
use tracker_core::track::Guess;
use tracker_core::video::{Codec, encode};

const VERSION: Version = Version {
    clip: 1,
    revision: 1,
};

/// An engine and a folder with the sample clip in it.
struct Bench {
    native: Native,
    folder: TempDir,
}

impl Bench {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        demo::write(&folder.path().join("a.mp4")).unwrap();
        Self {
            native: Native::new(Arc::new(|| {})),
            folder,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// All news up to and including the first that is `last`.
    fn until(&mut self, last: impl Fn(&News) -> bool) -> Vec<News> {
        let began = Instant::now();
        let mut told = Vec::new();
        while !told.last().is_some_and(&last) {
            assert!(began.elapsed() < Duration::from_secs(60), "{told:?}");
            match self.native.news() {
                Some(news) => told.push(news),
                None => thread::sleep(Duration::from_millis(1)),
            }
        }
        told
    }

    /// What came of opening something.
    fn open(&mut self, job: Job) -> News {
        self.native.start(job);
        self.answer()
    }

    fn answer(&mut self) -> News {
        let mut told = self.until(|news| {
            matches!(
                news,
                News::Opened(_) | News::NotOpened(_) | News::VideoMissing(_)
            )
        });
        told.pop().unwrap()
    }

    fn opened(&mut self, job: Job) -> Opened {
        match self.open(job) {
            News::Opened(opened) => *opened,
            other => panic!("{other:?}"),
        }
    }

    fn open_clip(&mut self) -> Opened {
        let path = self.path("a.mp4");
        self.opened(Job::Open(path))
    }

    /// Ask for pictures and take what comes until that is done.
    fn show(&mut self, request: u64, from: usize, to: usize) -> Vec<Picture> {
        self.native.start(Job::Show { request, from, to });
        pictures(self.until(|news| is_shown(news, request)))
    }

    fn save(&mut self, project: &Project, name: &str) -> PathBuf {
        let to = self.path(name);
        self.native.start(Job::Save {
            project: Box::new(project.clone()),
            to: to.clone(),
            version: VERSION,
            replace: false,
        });
        self.until(|news| matches!(news, News::Saved { .. }));
        to
    }

    /// Nothing more comes, and nothing is still being worked on.
    fn is_quiet(&mut self) -> bool {
        thread::sleep(Duration::from_millis(500));
        self.native.news().is_none()
    }
}

fn is_shown(news: &News, wanted: u64) -> bool {
    matches!(news, News::Shown { request } if *request == wanted)
}

fn pictures(told: Vec<News>) -> Vec<Picture> {
    let picture = |news| match news {
        News::Picture(picture) => Some(picture),
        _ => None,
    };
    told.into_iter().filter_map(picture).collect()
}

fn frames(pictures: &[Picture]) -> Vec<usize> {
    pictures.iter().map(|p| p.frame).collect()
}

fn follow_ball(start: usize) -> Job {
    follow_ball_to(demo::FRAMES - 1, start)
}

fn follow_ball_to(end: usize, start: usize) -> Job {
    Job::Follow {
        start,
        end,
        circle: Circle::Drawn {
            centre: demo::pixel(demo::time(start)),
            radius: Scene::default().radius,
        },
        run: 0,
    }
}

/// A picture as bright as its number.
fn flat(n: usize) -> Yuv {
    Yuv::new(64, 48, vec![n as u8; Yuv::byte_len(64, 48)]).unwrap()
}

fn grey(path: &Path, codec: Codec, frames: usize) {
    encode(path, 30.0, codec, None, (0..frames).map(flat)).unwrap();
}

#[test]
fn pictures_come_in_order_and_then_the_request_is_done() {
    let mut bench = Bench::new();
    let clip = bench.open_clip().clip;
    assert_eq!((clip.times.len(), clip.sample), (demo::FRAMES, false));
    let shown = bench.show(1, 0, 24);
    assert_eq!(frames(&shown), Vec::from_iter(0..=24));
    assert_eq!(shown[0].image.width, clip.width);
    // Straight on, back, and a little ahead.
    for (request, from, to) in [(2, 25, 40), (3, 10, 20), (4, 24, 26), (5, 50, 59)] {
        assert_eq!(
            frames(&bench.show(request, from, to)),
            Vec::from_iter(from..=to)
        );
    }
}

/// However a frame is reached, it shows its own picture, even if the times between
/// frames vary.
#[test]
fn every_way_to_a_frame_shows_that_frame() {
    let mut bench = Bench::new();
    let path = bench.path("uneven.mkv");
    let times = Some("(N+0.3*sin(N*1.7))/30");
    encode(&path, 30.0, Codec::Lossless, times, (0..200).map(flat)).unwrap();
    bench.opened(Job::Open(path));
    // The start, one on, one back, a little ahead, far ahead, far back, the end.
    let places = [0, 1, 0, 30, 31, 30, 150, 151, 20, 80, 81, 142, 199, 198];
    for (request, frame) in places.into_iter().enumerate() {
        let shown = bench.show(request as u64, frame, frame);
        assert_eq!(frames(&shown), [frame]);
        assert!(*shown[0].image == flat(frame), "{frame} after {request}");
    }
}

#[test]
fn a_followed_picture_is_the_same_as_a_shown_one() {
    let mut bench = Bench::new();
    bench.open_clip();
    let shown = bench.show(1, 0, 59);
    bench.native.start(follow_ball(0));
    let told = bench.until(|news| matches!(news, News::FollowingEnded));
    let steps: Vec<usize> = told
        .iter()
        .filter_map(|news| match news {
            News::Step(step) => Some(step.frame),
            _ => None,
        })
        .collect();
    assert_eq!(steps, Vec::from_iter(0..demo::FRAMES));
    let followed = pictures(told);
    assert!(!followed.is_empty());
    for picture in followed {
        assert!(picture == shown[picture.frame], "{}", picture.frame);
    }
}

#[test]
fn following_stops_at_the_end_asked_for() {
    let mut bench = Bench::new();
    bench.open_clip();
    bench.native.start(follow_ball_to(25, 10));
    let told = bench.until(|news| matches!(news, News::FollowingEnded));
    let steps: Vec<usize> = told
        .iter()
        .filter_map(|news| match news {
            News::Step(step) => Some(step.frame),
            _ => None,
        })
        .collect();
    assert_eq!(steps, Vec::from_iter(10..=25));
}

#[test]
fn a_request_interrupted_by_following_is_finished_afterwards() {
    let mut bench = Bench::new();
    bench.open_clip();
    bench.native.start(Job::Show {
        request: 1,
        from: 0,
        to: 40,
    });
    bench.native.start(follow_ball(0));
    bench.native.start(Job::StopFollowing);
    let told = bench.until(|news| is_shown(news, 1));
    assert!(!told.iter().any(|news| matches!(news, News::Step(_))));
    assert_eq!(frames(&pictures(told)), Vec::from_iter(0..=40));
}

/// Whatever else is being done, and also when there is nothing to find.
#[test]
fn every_look_at_a_picture_is_answered() {
    let mut bench = Bench::new();
    bench.open_clip();
    let shown = bench.show(1, 0, 0);
    bench.native.start(follow_ball(0));
    let looks = [shown[0].image.clone(), flat(100).into()];
    for (request, picture) in (1..).zip(looks) {
        let at = demo::pixel(0.0);
        let is_blank = picture.width == 64;
        bench.native.start(Job::Look {
            request,
            picture,
            at,
        });
        let told = bench.until(|news| matches!(news, News::Looked { .. }));
        let Some(News::Looked { request: of, guess }) = told.last() else {
            panic!("{told:?}");
        };
        assert_eq!(*of, request);
        assert_eq!(*guess == Guess::Nothing, is_blank, "{guess:?}");
    }
}

#[test]
fn no_steps_come_after_stopping_or_from_the_run_before() {
    let mut bench = Bench::new();
    bench.open_clip();
    bench.native.start(follow_ball(0));
    bench.until(|news| matches!(news, News::Step(_)));
    bench.native.start(follow_ball(30));
    let told = bench.until(|news| matches!(news, News::FollowingEnded));
    for news in told {
        assert!(!matches!(news, News::Step(step) if step.frame < 30));
    }
    bench.native.start(follow_ball(0));
    bench.until(|news| matches!(news, News::Step(_)));
    bench.native.start(Job::StopFollowing);
    assert!(bench.is_quiet());
}

#[test]
fn a_request_ends_when_the_clip_is_damaged_or_gone() {
    let mut bench = Bench::new();
    let path = bench.path("grey.mkv");
    grey(&path, Codec::Lossless, 200);
    bench.opened(Job::Open(path.clone()));
    let whole = fs::read(&path).unwrap();
    // Cut short after it was opened, as when a copy to a USB stick is stopped.
    fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    let shown = frames(&bench.show(1, 0, 199));
    assert!((1..200).contains(&shown.len()), "{}", shown.len());
    assert_eq!(shown, Vec::from_iter(0..shown.len()));
    fs::remove_file(&path).unwrap();
    assert!(bench.show(2, 0, 24).is_empty());
    bench.native.start(follow_ball(0));
    bench.until(|news| matches!(news, News::FollowingFailed(_)));
    // Put back, it can be shown again.
    fs::write(&path, &whole).unwrap();
    assert_eq!(bench.show(3, 0, 24).len(), 25);
}

#[test]
fn something_given_up_never_opens_afterwards() {
    let mut bench = Bench::new();
    grey(&bench.path("b.mp4"), Codec::Mpeg4 { quality: 3 }, 5);
    let (a, b) = (bench.path("a.mp4"), bench.path("b.mp4"));
    bench.native.start(Job::Open(a.clone()));
    bench.native.start(Job::StopOpening);
    assert!(bench.is_quiet());
    // A second file replaces the first.
    bench.native.start(Job::Open(a));
    assert_eq!(bench.opened(Job::Open(b)).clip.name, "b.mp4");
    assert!(bench.is_quiet());
}

#[test]
fn asking_twice_opens_once() {
    let mut bench = Bench::new();
    let a = bench.path("a.mp4");
    bench.native.start(Job::Open(a.clone()));
    bench.opened(Job::Open(a.clone()));
    assert!(bench.is_quiet());
    // Once it is open, asking again opens it afresh.
    bench.opened(Job::Open(a));
}

#[test]
fn a_clip_that_cannot_be_opened_leaves_the_one_before() {
    let mut bench = Bench::new();
    bench.open_clip();
    fs::write(bench.path("notes.mp4"), "Not a video.").unwrap();
    for name in ["notes.mp4", "nowhere.mp4", "nowhere.motion"] {
        let path = bench.path(name);
        let told = bench.open(Job::Open(path));
        assert!(matches!(told, News::NotOpened(_)), "{name}: {told:?}");
    }
    assert_eq!(bench.show(1, 0, 5).len(), 6);
}

#[test]
fn a_saved_project_opens_with_its_video() {
    let mut bench = Bench::new();
    let mut project = bench.open_clip().project;
    project.filmed_at = Some(240.0);
    let file = bench.save(&project, "a.motion");
    let again = bench.opened(Job::Open(file.clone()));
    assert_eq!((again.project, again.file), (project, Some(file)));
}

#[test]
fn a_project_waits_for_the_right_video() {
    let mut bench = Bench::new();
    let project = bench.open_clip().project;
    let file = bench.save(&project, "a.motion");
    let renamed = bench.path("throw.mp4");
    fs::rename(bench.path("a.mp4"), &renamed).unwrap();
    let missing = |news| match news {
        News::VideoMissing(waiting) => waiting,
        other => panic!("{other:?}"),
    };
    let waiting = missing(bench.open(Job::Open(file.clone())));
    let expected = NoVideo {
        project: project.clone(),
        file: Some(file.clone()),
        recovered: None,
        why: None,
        some_at: None,
    };
    assert_eq!(*waiting, expected);
    // The wrong video, and none at all, say why and lose nothing.
    grey(&bench.path("b.mp4"), Codec::Mpeg4 { quality: 3 }, 5);
    for name in ["b.mp4", "nowhere.mp4"] {
        let video = bench.path(name);
        let waiting = waiting.clone();
        let still = missing(bench.open(Job::Attach { waiting, video }));
        assert!(still.why.is_some(), "{name}");
        assert_eq!(
            (&still.project, still.file.as_ref()),
            (&project, Some(&file))
        );
    }
    // A video with the project's name for it that is another one.
    fs::rename(bench.path("b.mp4"), bench.path("a.mp4")).unwrap();
    let other = missing(bench.open(Job::Open(file.clone())));
    assert!(other.why.unwrap().contains("not the video"));
    let opened = bench.opened(Job::Attach {
        waiting,
        video: renamed,
    });
    assert_eq!(opened.file, Some(file));
    assert_eq!(opened.clip.name, "throw.mp4");
    // Saved now, it finds the video by its new name.
    assert_eq!(opened.project.clip.name, "throw.mp4");
}

#[test]
fn a_project_made_with_the_sample_opens_without_the_clip() {
    let mut bench = Bench::new();
    let opened = bench.opened(Job::Sample);
    assert!(opened.clip.sample);
    let file = bench.save(&opened.project, "sample.motion");
    // As if the program had been started again.
    bench.native = Native::new(Arc::new(|| {}));
    assert!(bench.opened(Job::Open(file.clone())).clip.sample);
    // Somebody's own video of that name comes first, and is not the sample.
    fs::rename(bench.path("a.mp4"), bench.path(&opened.clip.name)).unwrap();
    assert!(!bench.opened(Job::Open(file)).clip.sample);
}

/// As when a project is open in two windows.
#[test]
fn what_another_window_saved_is_not_replaced_unasked() {
    let (mut one, mut other) = (Bench::new(), Bench::new());
    let mut project = one.open_clip().project;
    let file = one.save(&project, "a.motion");
    let save = |bench: &mut Bench, project: &Project, replace| {
        bench.native.start(Job::Save {
            project: Box::new(project.clone()),
            to: file.clone(),
            version: VERSION,
            replace,
        });
        let is_answer =
            |news: &News| matches!(news, News::Saved { .. } | News::ChangedElsewhere { .. });
        matches!(bench.until(is_answer).last(), Some(News::Saved { .. }))
    };
    let mut theirs = other.opened(Job::Open(file.clone())).project;
    theirs.filmed_at = Some(240.0);
    assert!(save(&mut other, &theirs, false));

    project.filmed_at = Some(120.0);
    assert!(!save(&mut one, &project, false));
    assert_eq!(Project::open(&file).unwrap(), theirs);
    assert!(save(&mut one, &project, true));
    assert_eq!(Project::open(&file).unwrap(), project);
    // Now it is this one's again, and not the other's.
    assert!(save(&mut one, &project, false));
    assert!(!save(&mut other, &theirs, false));

    // Written anew by a backup, say, but with the same in it.
    let bytes = fs::read(&file).unwrap();
    fs::write(&file, bytes).unwrap();
    assert!(save(&mut one, &project, false));
    fs::remove_file(&file).unwrap();
    assert!(save(&mut one, &project, false));
    // Opening it again takes over what is there, but giving up on that does not.
    assert!(save(&mut other, &theirs, true));
    one.native.start(Job::Open(file.clone()));
    one.native.start(Job::StopOpening);
    assert!(one.is_quiet());
    assert!(!save(&mut one, &project, false));
    one.opened(Job::Open(file.clone()));
    assert!(save(&mut one, &project, false));
}

#[test]
fn files_are_written_in_order_and_before_the_program_ends() {
    let mut bench = Bench::new();
    let mut project = bench.open_clip().project;
    let to = bench.path("a.motion");
    for revision in 1..=20 {
        project.filmed_at = Some(100.0 + revision as f64);
        bench.native.start(Job::Save {
            project: Box::new(project.clone()),
            to: to.clone(),
            version: Version { clip: 1, revision },
            replace: false,
        });
    }
    let is_last =
        |news: &News| matches!(news, News::Saved { version, .. } if version.revision == 20);
    let told = bench.until(is_last);
    assert_eq!(told.len(), 20);
    assert_eq!(Project::open(&to).unwrap(), project);

    let small = TableToSave {
        format: &FORMATS[0],
        table: Table::new(vec![Column::text("t", ["x"])]).unwrap(),
        origin: Origin::default(),
    };
    let table = |path: PathBuf| Job::SaveTable {
        table: Box::new(small.clone()),
        to: path,
    };
    let nowhere = bench.path("nowhere").join("a.csv");
    bench.native.start(table(nowhere));
    bench.until(|news| matches!(news, News::Failed(_)));
    let last = bench.path("a.csv");
    bench.native.start(table(last.clone()));
    let Bench { native, folder } = bench;
    drop(native);
    assert_eq!(fs::read_to_string(last).unwrap(), "\u{feff}t\r\nx\r\n");
    drop(folder);
}

/// Whether any program has the file open in a way that keeps it from being deleted.
#[cfg(windows)]
fn is_held(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE: u32 = 0x0001_0000;
    const BY_ANOTHER_PROGRAM: i32 = 32;
    // This only asks for the right to delete it. To share is the default.
    let asked = fs::OpenOptions::new().access_mode(DELETE).open(path);
    asked.is_err_and(|why| why.raw_os_error() == Some(BY_ANOTHER_PROGRAM))
}

/// Whether any program has the file open.
#[cfg(target_os = "linux")]
fn is_held(path: &Path) -> bool {
    let processes = fs::read_dir("/proc").unwrap().flatten();
    let files = processes.filter_map(|process| fs::read_dir(process.path().join("fd")).ok());
    let mut open = files.flatten().flatten();
    open.any(|file| fs::read_link(file.path()).is_ok_and(|to| to == path))
}

/// Whether any program has the file open.
#[cfg(target_os = "macos")]
fn is_held(path: &Path) -> bool {
    let asked = std::process::Command::new("lsof").arg(path).output();
    !asked.unwrap().stdout.is_empty()
}

/// Closed at different moments while ffmpeg reads the clip. How long opening takes
/// differs from one time to the next, so this counts only the times it was caught.
#[test]
fn a_clip_can_be_deleted_once_the_window_closed_while_opening_it() {
    const TIMES: u64 = 8;
    let bench = Bench::new();
    let long = bench.path("long.mkv");
    grey(&long, Codec::Lossless, 20_000);
    let mut caught = 0;
    for attempt in 0..100 {
        let copy = bench.path(&format!("{attempt}.mkv"));
        fs::copy(&long, &copy).unwrap();
        let mut native = Native::new(Arc::new(|| {}));
        native.start(Job::Open(copy.clone()));
        let mut news = None;
        while news.is_none() && !is_held(&copy) {
            thread::sleep(Duration::from_millis(1));
            news = native.news();
        }
        let later = Duration::from_millis(5 * (attempt % TIMES));
        thread::sleep(later);
        let was_opening = news.or_else(|| native.news()).is_none();
        drop(native);
        // Windows does not delete a file that is open. The others have to be asked.
        let still_open = cfg!(unix) && is_held(&copy);
        fs::remove_file(&copy).unwrap_or_else(|why| panic!("{later:?}: {why}"));
        if was_opening {
            assert!(!still_open, "still open, {later:?} after it was read");
            caught += 1;
        }
        if caught == TIMES {
            return;
        }
    }
    panic!("caught while opening only {caught} times");
}

/// With an ffmpeg that goes wrong when told to.
#[cfg(unix)]
mod faulty {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;
    use tracker_core::video::find_ffmpeg;

    const FOLDER: &str = "FAULTY_TEST_FOLDER";

    /// Notes the process of each start. It never answers while there is a file called `stall`. One
    /// called `cut` makes it stop after that many bytes of pictures, once or, with
    /// one called `always`, every time.
    fn write_ffmpeg(path: &Path) {
        let real = find_ffmpeg().unwrap();
        let script = format!(
            "#!/bin/sh\n\
             echo $$ >> \"${FOLDER}/log\"\n\
             [ -e \"${FOLDER}/stall\" ] && exec sleep 60\n\
             case \"$*\" in *\"-f rawvideo -\")\n\
             if n=$(cat \"${FOLDER}/cut\" 2>/dev/null); then\n\
             [ -e \"${FOLDER}/always\" ] || rm \"${FOLDER}/cut\"\n\
             \"{0}\" \"$@\" | head -c \"$n\"; exit 1\n\
             fi;; esac\n\
             exec \"{0}\" \"$@\"\n",
            real.display()
        );
        fs::write(path, script).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Run part of the test called `name` with it. It takes another process, as that
    /// is the only way to give it another ffmpeg.
    fn with_faults(name: &str, part: impl Fn(&Path)) {
        if let Some(folder) = std::env::var_os(FOLDER) {
            return part(Path::new(&folder));
        }
        let folder = tempfile::tempdir().unwrap();
        let ffmpeg = folder.path().join("ffmpeg");
        write_ffmpeg(&ffmpeg);
        let output = Command::new(std::env::current_exe().unwrap())
            .args([&format!("faulty::{name}"), "--exact"])
            .env(FOLDER, folder.path())
            .env("TRACKER_FFMPEG", &ffmpeg)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(said.contains("1 passed"), "{said}");
    }

    #[test]
    fn pictures_after_the_decoder_failed_are_shown() {
        let name = "pictures_after_the_decoder_failed_are_shown";
        with_faults(name, |folder| {
            let mut bench = Bench::new();
            let clip = bench.open_clip().clip;
            // It fails part way through the picture of frame 10.
            let bytes = Yuv::byte_len(clip.width, clip.height) * 21 / 2;
            fs::write(folder.join("cut"), bytes.to_string()).unwrap();
            let shown = bench.show(1, 0, 24);
            assert_eq!(frames(&shown), Vec::from_iter(0..=24));
            assert!(!folder.join("cut").exists());
            // The same pictures as when nothing fails.
            assert!(shown == bench.show(2, 0, 24));
        });
    }

    #[test]
    fn a_clip_damaged_all_over_does_not_start_ffmpeg_for_ever() {
        let name = "a_clip_damaged_all_over_does_not_start_ffmpeg_for_ever";
        with_faults(name, |folder| {
            let started = || {
                let log = fs::read_to_string(folder.join("log")).unwrap();
                log.lines().count()
            };
            let mut bench = Bench::new();
            let clip = bench.open_clip().clip;
            // A picture and a half each time.
            let bytes = Yuv::byte_len(clip.width, clip.height) * 3 / 2;
            fs::write(folder.join("cut"), bytes.to_string()).unwrap();
            fs::write(folder.join("always"), "").unwrap();
            let before = started();
            let shown = frames(&bench.show(1, 0, 59));
            assert!(shown.starts_with(&[0]) && shown.len() < 60, "{shown:?}");
            assert!(shown.is_sorted_by(|a, b| a < b), "{shown:?}");
            // Going to a place in the middle can take two starts.
            assert!(started() - before <= 12, "{}", started() - before);
            // It still answers, and is well again when the clip is.
            fs::remove_file(folder.join("cut")).unwrap();
            assert_eq!(frames(&bench.show(2, 0, 24)), Vec::from_iter(0..=24));
        });
    }

    #[test]
    fn no_ffmpeg_is_left_running() {
        with_faults("no_ffmpeg_is_left_running", |folder| {
            let ffmpeg = Processes(folder.to_owned());
            let running = || ffmpeg.running();
            let mut bench = Bench::new();
            bench.open_clip();
            // One picture of many, so that ffmpeg waits to hand over the rest.
            bench.show(1, 30, 30);
            assert_eq!(running(), 1);
            bench.show(2, 0, 0);
            assert_eq!(running(), 1);
            drop(bench.native);
            assert_eq!(running(), 0);
            // Nor by following.
            let mut bench = Bench::new();
            bench.open_clip();
            bench.native.start(follow_ball(0));
            bench.until(|news| matches!(news, News::Step(_)));
            drop(bench.native);
            assert_eq!(running(), 0);
        });
    }

    /// Every ffmpeg started, from the notes it leaves.
    struct Processes(PathBuf);

    impl Processes {
        fn started(&self) -> usize {
            let log = fs::read_to_string(self.0.join("log"));
            log.map_or(0, |log| log.lines().count())
        }

        fn running(&self) -> usize {
            let log = fs::read_to_string(self.0.join("log")).unwrap();
            let runs = |process: &&str| {
                let asked = Command::new("kill").args(["-0", process]).output();
                asked.unwrap().status.success()
            };
            log.lines().filter(runs).count()
        }

        fn wait_for(&self, what: &str, done: impl Fn(&Self) -> bool) {
            let began = Instant::now();
            while !done(self) {
                assert!(began.elapsed() < Duration::from_secs(5), "no {what}");
                thread::sleep(Duration::from_millis(5));
            }
        }
    }

    /// Opening takes long for a large file or on a slow drive.
    #[test]
    fn giving_up_on_opening_stops_ffmpeg() {
        with_faults("giving_up_on_opening_stops_ffmpeg", |folder| {
            let ffmpeg = Processes(folder.to_owned());
            let stall = folder.join("stall");
            let mut bench = Bench::new();
            let (a, b) = (bench.path("a.mp4"), bench.path("b.mp4"));
            fs::copy(&a, &b).unwrap();
            let project = bench.open_clip().project;
            let project = bench.save(&project, "a.motion");
            // The clip on show has one of its own.
            let shown = ffmpeg.running();
            for job in [Job::Open(b.clone()), Job::Open(project), Job::Sample] {
                fs::write(&stall, "").unwrap();
                let before = ffmpeg.started();
                bench.native.start(job.clone());
                ffmpeg.wait_for("start", |f| f.started() > before);
                bench.native.start(Job::StopOpening);
                ffmpeg.wait_for("end", |f| f.running() <= shown);
                assert!(bench.is_quiet());
                // Nothing is in the way of trying again.
                fs::remove_file(&stall).unwrap();
                bench.opened(job);
            }

            // Opening something else gives up on it too.
            fs::write(&stall, "").unwrap();
            let before = ffmpeg.started();
            bench.native.start(Job::Open(a));
            ffmpeg.wait_for("start", |f| f.started() > before);
            fs::remove_file(&stall).unwrap();
            bench.opened(Job::Open(b));
            ffmpeg.wait_for("end", |f| f.running() <= shown);
        });
    }

    #[test]
    fn closing_the_window_stops_what_is_being_opened() {
        let name = "closing_the_window_stops_what_is_being_opened";
        with_faults(name, |folder| {
            let ffmpeg = Processes(folder.to_owned());
            for sample in [false, true] {
                let _ = fs::remove_file(folder.join("stall"));
                let mut bench = Bench::new();
                let clip = Job::Open(bench.path("a.mp4"));
                fs::write(folder.join("stall"), "").unwrap();
                let before = ffmpeg.started();
                bench.native.start(if sample { Job::Sample } else { clip });
                ffmpeg.wait_for("start", |f| f.started() > before);
                drop(bench.native);
                assert_eq!(ffmpeg.running(), 0, "{sample}");
            }
        });
    }

    /// As on a network drive that has stopped answering.
    #[test]
    fn a_file_that_does_not_answer_is_read_only_once() {
        with_faults("a_file_that_does_not_answer_is_read_only_once", with_stalls);
    }

    fn with_stalls(folder: &Path) {
        let ffmpeg = Processes(folder.to_owned());
        let stall = folder.join("stall");
        let mut bench = Bench::new();
        let a = bench.path("a.mp4");
        let b = bench.path("b.mp4");
        fs::copy(&a, &b).unwrap();

        // While showing the open clip.
        bench.open_clip();
        fs::write(&stall, "").unwrap();
        let before = ffmpeg.started();
        for request in 1..=3 {
            bench.native.start(Job::Show {
                request,
                from: 0,
                to: 9,
            });
            assert!(bench.is_quiet());
        }
        for _ in 0..2 {
            let told = bench.open(Job::Open(a.clone()));
            assert!(
                matches!(&told, News::NotOpened(why) if why.contains("still being read")),
                "{told:?}"
            );
        }
        assert_eq!(ffmpeg.started(), before + 1);
        let shown = ffmpeg.running();

        // While opening, and giving up on it. Each stops before the next starts.
        for _ in 0..2 {
            bench.native.start(Job::Open(b.clone()));
            assert!(bench.is_quiet());
            assert_eq!(ffmpeg.running(), shown + 1);
            bench.native.start(Job::StopOpening);
            ffmpeg.wait_for("end", |f| f.running() == shown);
        }
        assert_eq!(ffmpeg.started(), before + 3);

        // While making the sample.
        bench.native.start(Job::Sample);
        assert!(bench.is_quiet());
        bench.native.start(Job::StopOpening);

        // Any other file still opens, and so does the sample.
        fs::remove_file(&stall).unwrap();
        let c = bench.path("c.mp4");
        fs::copy(&a, &c).unwrap();
        let began = Instant::now();
        assert_eq!(bench.opened(Job::Open(c.clone())).clip.name, "c.mp4");
        assert!(bench.opened(Job::Sample).clip.sample);
        assert!(began.elapsed() < Duration::from_secs(20));
        bench.opened(Job::Open(c));
        assert_eq!(bench.show(1, 0, 9).len(), 10);
    }
}
