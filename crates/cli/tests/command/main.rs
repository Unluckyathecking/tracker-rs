//! The program as a user runs it.

mod blurred;
mod camera;
mod from_tracker;
mod lost;
mod numbered;
mod pictures;
mod same;
mod still;
mod strangers;
mod stretch;
mod tables;
mod units;

use std::fs;
use std::ops::Range;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use tracker_core::analysis::{AboutLine, Distance};
use tracker_core::calibration::Scale;
use tracker_core::demo;
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::{
    Axis, BEFORE_A_MISS, Clip, FAST, FitChoice, Mark, Project, TrackedObject,
};
use tracker_core::synth::{Pose, Scene};
use tracker_core::video::{Codec, encode};

const TRACK: [&str; 6] = [
    "track",
    CLIP,
    "--at",
    "80,400",
    "--scale",
    "33,410,33,150=1m",
];

/// Spaces, and letters that no single Windows code page has together.
const CLIP: &str = "μπάλα 球 é.mp4";

/// A folder of its own for each test, removed afterwards.
struct Folder(PathBuf);

struct Said {
    code: Option<i32>,
    results: String,
    notes: String,
}

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("opt-track {name} κίνηση 运动 {}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn with_clip(name: &str) -> Self {
        let folder = Self::new(name);
        demo::write(&folder.0.join(CLIP)).unwrap();
        folder
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_opt-track"));
        command.current_dir(&self.0).args(args);
        command
    }

    fn run(&self, args: &[&str]) -> Said {
        let output = self.command(args).output().unwrap();
        Said {
            code: output.status.code(),
            results: String::from_utf8(output.stdout).unwrap(),
            notes: String::from_utf8(output.stderr).unwrap(),
        }
    }

    fn works(&self, args: &[&str]) -> Said {
        let said = self.run(args);
        assert_eq!(said.code, Some(0), "{args:?}: {}", said.notes);
        said
    }

    /// Run something that must go wrong, printing no results. Gives what it said.
    fn fails(&self, code: i32, args: &[&str]) -> String {
        let said = self.run(args);
        assert_eq!(said.code, Some(code), "{args:?}: {}", said.notes);
        assert_eq!(said.results, "", "{args:?}");
        said.notes
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.0.join(name)).unwrap()
    }

    fn save(&self, name: &str, project: &Project) {
        project.save(&self.0.join(name)).unwrap();
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn with<'a>(more: &[&'a str]) -> Vec<&'a str> {
    [&TRACK[..], more].concat()
}

/// Objects that moved 10 pixels a frame, with no video at hand.
fn made_up(names: &[&str]) -> Project {
    let mut project = Project::new(Clip {
        name: "gone.mp4".into(),
        width: 640,
        height: 480,
        frames: 100,
        rate: 25.0,
    });
    for (n, name) in names.iter().enumerate() {
        project.objects.push(TrackedObject::new(*name));
        for frame in 0..5 {
            let at = Point::new(10.0 * frame as f64, 100.0 * n as f64);
            project.put(n, frame, Mark::by_hand(frame as f64 / 25.0, at, 5.0));
        }
    }
    project
}

#[test]
fn from_sample_clip_to_g_and_a_table() {
    let folder = Folder::new("throw");
    let said = folder.works(&["demo", CLIP]);
    assert!(said.notes.contains("opt-track track"), "{}", said.notes);
    let said = folder.works(&["info", CLIP]);
    assert!(said.results.starts_with("640 x 480 pixels, 60 frames"));
    assert_eq!(said.notes, "");

    let more = "--fit y=parabola --mass 0.058+-0.002 --csv a.csv --project a.motion --timings";
    let said = folder.works(&with(&more.split(' ').collect::<Vec<_>>()));
    assert!(said.results.starts_with("60 positions.\ny = y0 + v0 t"));
    for note in ["Following", "Saved a.motion", "Wrote a.csv", "Opening"] {
        assert!(said.notes.contains(note), "{}", said.notes);
        assert!(!said.results.contains(note), "{}", said.results);
    }
    assert!(
        !said.notes.contains("mass is treated as exact"),
        "{}",
        said.notes
    );
    // A full disk can then only cost the table.
    let place = |note: &str| said.notes.find(note);
    assert!(place("Saved a.motion") < place("Wrote a.csv"));
    let a = said.results.lines().find_map(|l| l.strip_prefix("  a = "));
    let words: Vec<&str> = a.unwrap().split(' ').collect();
    let [value, "±", half, "m/s^2"] = words[..] else {
        panic!("{words:?}");
    };
    let (value, half): (f64, f64) = (value.parse().unwrap(), half.parse().unwrap());
    assert!((value + demo::G).abs() <= half && half < 0.2, "{words:?}");

    // What each ± covers, beside the curve and with the table.
    let covers = [
        "For lengths, speeds and accelerations ±",
        "For y0, v0 and a ±",
        "If tracking is off the same way for several frames, values may be less certain than stated.",
    ];
    assert!(
        covers.iter().all(|text| said.notes.contains(text)),
        "{}",
        said.notes
    );

    // Once with the table and once with the curve.
    let beyond = "does not cover a scale nearer to the camera or further away than the object";
    assert_eq!(said.notes.matches(beyond).count(), 2, "{}", said.notes);

    let table = folder.read("a.csv");
    let said_in_table = [covers[0], covers[2], beyond];
    assert!(said_in_table.iter().all(|text| table.contains(text)));
    assert_eq!(table.lines().count(), 1 + demo::FRAMES);
    for (frame, line) in table.lines().skip(1).enumerate() {
        let cells: Vec<&str> = line.split(',').collect();
        let cell = |n: usize| cells[n].parse::<f64>().unwrap();
        // Counted from where it was in the first frame.
        let moved = demo::place(demo::time(frame));
        let off = Point::new(cell(3), cell(5)).distance(moved);
        // A pixel is 0.004 m.
        assert!(off < 0.006, "frame {frame} is {off} m out");
    }

    // The same numbers come back from the project alone, ready to be piped.
    fs::remove_file(folder.0.join(CLIP)).unwrap();
    let said = folder.works(&["export", "a.motion"]);
    // Other programs would take a mark for UTF-8, or the end of a line on Windows, for a
    // part of the first and last cells.
    assert!(said.results.starts_with("Frame,") && !said.results.contains('\r'));
    let file = table.strip_prefix('\u{feff}').expect("a mark for UTF-8");
    assert_eq!(said.results, file.replace("\r\n", "\n"));
    assert!(said.notes.contains("  a = "), "{}", said.notes);
    let neighbours = "Note: Neighbouring speeds are worked out from some of the same marks";
    assert_eq!(said.notes.matches(neighbours).count(), 1, "{}", said.notes);
    assert!(!said.results.contains("Note: "), "{}", said.results);
    assert!(
        covers.iter().all(|text| said.notes.contains(text)),
        "{}",
        said.notes
    );
    let project = Project::open(&folder.0.join("a.motion")).unwrap();
    // As for every interval shown, 95 % of the time it is within this.
    let mass = project.objects[0].mass.unwrap();
    assert_eq!((mass.value, mass.sigma), (0.058, 0.002 / 1.96));
}

/// The marking on the ball could be the thing to follow, or the ball itself.
#[test]
fn an_unclear_place_lists_what_to_type() {
    let folder = Folder::with_clip("unclear");
    let said = folder.fails(1, &["track", CLIP, "--at", "87,400"]);
    assert!(!said.contains(CLIP), "{said}");
    let options: Vec<Vec<&str>> = said
        .lines()
        .filter(|line| line.starts_with("  --at "))
        .map(|line| line.split_whitespace().collect())
        .collect();
    let ball = options.iter().find(|option| {
        let radius: f64 = option[3].parse().unwrap();
        (13.0..15.0).contains(&radius)
    });
    let ball = ball.unwrap_or_else(|| panic!("{said}"));
    let said = folder.works(&[&["track", CLIP], &ball[..]].concat());
    assert!(said.results.starts_with("60 positions."), "{}", said.notes);
}

/// A ball in the first picture only, clicked well off its middle.
#[test]
fn a_ball_that_is_gone_at_once_leaves_no_position() {
    let folder = Folder::new("gone");
    let (width, height) = (480, 360);
    let picture = |ball: f64| {
        let place = |k: usize| Point::new((k % width) as f64 + 0.5, (k / width) as f64 + 0.5);
        let is_ball = |k| place(k).distance(Point::new(200.0, 150.0)) < ball;
        let mut data: Vec<u8> = (0..width * height)
            .map(|k| if is_ball(k) { 220 } else { 100 })
            .collect();
        data.resize(Yuv::byte_len(width, height), 128);
        Yuv::new(width, height, data).unwrap()
    };
    let pictures = (0..24).map(|k| picture(if k == 0 { 40.0 } else { 0.0 }));
    encode(
        &folder.0.join("a.mkv"),
        30.0,
        Codec::Lossless,
        None,
        pictures,
    )
    .unwrap();
    let said = folder.fails(1, &["track", "a.mkv", "--at", "220,150"]);
    assert!(said.contains("middle far from the place given"), "{said}");
    let line = said.lines().find(|line| line.starts_with("  --at "));
    let typed: Vec<&str> = line.unwrap().split_whitespace().collect();
    // Whether it gives up or the part to use ends first.
    for end in ["23", "5", "1"] {
        let more = ["--end", end];
        let said = folder.works(&[&["track", "a.mkv"], &typed[..], &more].concat());
        let words = "the point there was removed.";
        assert_eq!(
            said.notes.matches(words).count(),
            1,
            "{end}: {}",
            said.notes
        );
        assert_eq!(said.results, "0 positions.\n", "{end}");
    }
    // With no picture after the click there is nothing against it.
    let said = folder.works(&[&["track", "a.mkv"], &typed[..], &["--end", "0"]].concat());
    assert_eq!(said.results, "1 positions.\n");
}

#[test]
fn nothing_is_overwritten() {
    let folder = Folder::with_clip("overwrite");
    let clip = fs::read(folder.0.join(CLIP)).unwrap();
    fs::write(folder.0.join("old"), "mine").unwrap();
    folder.save("made up.motion", &made_up(&["Ball"]));
    for args in [
        with(&["--csv", CLIP]),
        with(&["--project", CLIP]),
        with(&["--csv", "old"]),
        with(&["--project", "old"]),
        vec!["demo", CLIP],
        vec!["demo", "old"],
        vec!["export", "made up.motion", "--csv", "old"],
        vec!["export", "made up.motion", "--csv", "made up.motion"],
    ] {
        let said = folder.fails(1, &args);
        assert!(said.contains("already exists"), "{args:?}: {said}");
        // Said before the work, not after it.
        assert!(!said.contains("Following"), "{args:?}: {said}");
    }
    let said = folder.fails(1, &with(&["--csv", "new", "--project", "./new"]));
    assert!(said.contains("different names"), "{said}");
    assert!(!folder.0.join("new").exists());
    assert_eq!(fs::read(folder.0.join(CLIP)).unwrap(), clip);
    assert_eq!(folder.read("old"), "mine");
}

#[test]
fn the_project_is_safe_when_the_table_cannot_be_written() {
    let folder = Folder::with_clip("full");
    // No system takes a name this long.
    let name = "a".repeat(300);
    let said = folder.run(&with(&["--csv", &name, "--project", "a.motion"]));
    assert_eq!(said.code, Some(1), "{}", said.notes);
    assert!(said.notes.contains("Could not write"), "{}", said.notes);
    let next = r#"opt-track export "a.motion" --csv"#;
    assert!(said.notes.contains(next), "{}", said.notes);
    let table = folder.works(&["export", "a.motion"]).results;
    assert_eq!(table.lines().count(), 1 + demo::FRAMES);
}

#[test]
fn part_of_a_clip_can_be_used() {
    let folder = Folder::with_clip("part");
    let more = "--start 0 --end 9 --mass 0.2 --project a.motion";
    let said = folder.works(&with(&more.split(' ').collect::<Vec<_>>()));
    assert!(said.notes.contains("mass is treated as exact"));
    assert!(said.notes.contains("--mass 0.2+-"), "{}", said.notes);
    assert_eq!(said.results, "10 positions.\n");
    let range = Project::open(&folder.0.join("a.motion")).unwrap().range;
    assert_eq!(range.map(|r| (r.start, r.end)), Some((0, 9)));

    assert!(!said.notes.contains("same folder"), "{}", said.notes);
    fs::create_dir(folder.0.join("elsewhere")).unwrap();
    let said = folder.works(&with(&["--end", "9", "--project", "elsewhere/a.motion"]));
    assert!(said.notes.contains("same folder"), "{}", said.notes);
    assert!(!folder.read("elsewhere/a.motion").contains("κίνηση"));

    for (more, words) in [
        (vec!["--end", "60"], "the last frame is 59"),
        (vec!["--start", "60"], "the last frame is 59"),
        (vec!["--start", "5", "--end", "4"], "comes before"),
        (vec!["--origin", "1e9,0"], "Check the numbers"),
    ] {
        let said = folder.fails(1, &with(&more));
        assert!(said.contains(words), "{said}");
    }
    let said = folder.fails(1, &["track", CLIP, "--at", "9000,1"]);
    assert!(said.contains("640 by 480"), "{said}");
}

#[test]
fn mistakes_are_explained() {
    let folder = Folder::new("mistakes");
    // Refused before looking for the clip, which is not there.
    for (more, words) in [
        ("--mass 0 --project p", "more than zero"),
        ("--mass -1 --project p", "more than zero"),
        ("--mass 0.2+-0 --project p", "more than zero"),
        ("--mass 0.2+-1g --project p", "`1g` is not a number"),
        ("--mass 1", "--project"),
        ("--radius 0", "more than zero"),
        ("--filmed-at 0", "more than zero"),
        ("--angle nan", "not a number"),
        ("--smooth 2", "from 3 to 31"),
        ("--scale 1,2,3,4=1m2", "letters"),
        ("--scale 1,2,3,4==1+1", "number"),
        ("--scale 1,2,3,4=0m", "more than zero"),
        ("--scale -1,2,-1,2=1m", "same place"),
        ("--fit y=wiggle", "parabola"),
    ] {
        let line = format!("track none.mp4 --at 1,1 {more}");
        let said = folder.fails(2, &line.split(' ').collect::<Vec<_>>());
        assert!(said.contains(words), "{more}: {said}");
    }
    assert!(folder.fails(1, &with(&[])).contains("There is no file"));
    let said = folder.fails(1, &with(&["--csv", "no such folder/a.csv"]));
    assert!(said.contains("There is no folder"), "{said}");
    // An ending that makes ffmpeg write a file for each picture, under other names.
    for name in ["a%d.png", "a.txt", "a"] {
        assert!(folder.fails(1, &["demo", name]).contains("throw.mp4"));
    }
    assert_eq!(fs::read_dir(&folder.0).unwrap().count(), 0);
    fs::write(folder.0.join("notes.txt"), "hello").unwrap();
    assert!(folder.fails(1, &["info", "notes.txt"]).contains("MP4"));
    let said = folder.fails(1, &["export", "notes.txt"]);
    assert!(said.contains("not a project file"), "{said}");
    assert!(folder.works(&["--help"]).results.contains("exit code"));
}

#[test]
fn a_project_with_several_objects_needs_a_choice() {
    let folder = Folder::new("objects");
    folder.save("two", &made_up(&["Red", "Blue"]));
    for more in ["", " --object Green", " --object-number 3"] {
        let line = format!("export two{more}");
        let said = folder.fails(1, &line.split(' ').collect::<Vec<_>>());
        for words in ["--object-number 1", "\n  1  \"Red\"\n  2  \"Blue\""] {
            assert!(said.contains(words), "{said}");
        }
    }
    let height = |file: &str, option: &str, value: &str| {
        let table = folder.works(&["export", file, option, value]).results;
        let first = table.lines().nth(1).unwrap().to_owned();
        first.split(',').nth(5).unwrap().to_owned()
    };
    // Both count from the first of them, and the other says so.
    let note = "from the first mark of another object, \"Red\"";
    let said = |object: &str| folder.works(&["export", "two", "--object", object]).notes;
    assert!(said("Blue").contains(note), "{}", said("Blue"));
    assert!(!said("Red").contains(note), "{}", said("Red"));
    assert_eq!(height("two", "--object", "Red"), "0");
    assert_eq!(height("two", "--object", "Blue"), "-100");
    assert_eq!(height("two", "--object-number", "2"), "-100");

    // Seen before the first of them was, which leaves that one's numbers alone.
    let mut late = made_up(&["Red", "Blue"]);
    late.objects[0].marks.retain(|frame, _| *frame >= 2);
    folder.save("late", &late);
    let times = |object: &str| -> Vec<f64> {
        let table = folder.works(&["export", "late", "--object", object]);
        let rows = table.results.lines().skip(1);
        rows.map(|row| row.split(',').nth(2).unwrap().parse().unwrap())
            .collect()
    };
    let is_near = |times: &[f64], real: &[f64]| {
        assert_eq!(times.len(), real.len());
        let mut pairs = times.iter().zip(real);
        assert!(pairs.all(|(a, b)| (a - b).abs() < 1e-6), "{times:?}");
    };
    is_near(&times("Red"), &[0.0, 0.04, 0.08]);
    is_near(&times("Blue"), &[-0.08, -0.04, 0.0, 0.04, 0.08]);

    folder.save("same", &made_up(&["Bob's", "Bob's"]));
    let said = folder.fails(1, &["export", "same", "--object", "Bob's"]);
    assert!(said.contains("\n  2  \"Bob's\""), "{said}");
    assert_eq!(height("same", "--object-number", "2"), "-100");
    folder.save("none", &made_up(&[]));
    assert!(folder.fails(1, &["export", "none"]).contains("no objects"));
    let mut empty = made_up(&["Red"]);
    empty.objects[0].marks.clear();
    folder.save("empty", &empty);
    assert!(
        folder
            .fails(1, &["export", "empty"])
            .contains("no positions")
    );
}

#[test]
fn a_curve_that_misses_the_points_gets_a_warning_and_shows_by_how_much() {
    let folder = Folder::with_clip("misses");
    let said = folder.works(&with(&["--fit", "y=line", "--csv", "a.csv"]));
    let warning = "Warning: The curve misses the points";
    assert_eq!(said.notes.matches(warning).count(), 1, "{}", said.notes);
    // One for each number of a line, and none that looks as good as any other.
    let unknown = said.results.matches(", uncertainty not known\n").count();
    assert_eq!(unknown, 2, "{}", said.results);
    assert!(!said.results.contains('±'), "{}", said.results);
    let meaning = "the uncertainties of these values are not known.";
    assert_eq!(said.notes.matches(meaning).count(), 1, "{}", said.notes);
    let table = folder.read("a.csv");
    assert_eq!(table.matches(warning).count(), 1, "{table}");
    assert!(table.contains("\"Distance from the curve / m\",\"± Distance"));
    assert_eq!(table.lines().count(), 1 + demo::FRAMES);

    let said = folder.works(&with(&["--fit", "y=parabola", "--csv", "b.csv"]));
    assert!(!said.notes.contains("Warning"), "{}", said.notes);
    assert_eq!(said.results.matches(" ± ").count(), 3, "{}", said.results);
    assert!(!said.results.contains("not known"), "{}", said.results);
    assert!(!folder.read("b.csv").contains("Warning"));
}

#[test]
fn positions_alone_need_no_warning_about_speeds() {
    let folder = Folder::new("positions");
    let mut project = made_up(&["Ball"]);
    folder.save("speeds", &project);
    // Two places are too few for a speed.
    project.objects[0].marks.retain(|frame, _| *frame < 2);
    folder.save("places", &project);
    for (file, times) in [("speeds", 1), ("places", 0)] {
        let said = folder.works(&["export", file]);
        let found = said.notes.matches("Neighbouring speeds").count();
        assert_eq!(found, times, "{file}: {}", said.notes);
    }
}

/// A clip of a ball that rolls along, except that it is not there in some frames.
fn write_rolling(folder: &Folder, name: &str, gone: Range<u64>) {
    let pictures = (0..40).map(|k| {
        let x = if gone.contains(&k) {
            -500.0
        } else {
            100.0 + 5.0 * k as f64
        };
        let centre = Point::new(x, 200.0);
        Scene::default().render(Pose { centre, angle: 0.0 }, k)
    });
    encode(&folder.0.join(name), 30.0, Codec::Lossless, None, pictures).unwrap();
}

#[test]
fn an_object_found_again_leaves_places_to_check() {
    let folder = Folder::new("again");
    write_rolling(&folder, "a.mkv", 15..18);
    let track = "track a.mkv --at 100,200 --project a";
    let said = folder.works(&track.split(' ').collect::<Vec<_>>()).notes;
    let project = Project::open(&folder.0.join("a")).unwrap();
    let count = project.to_check(0).len();
    // Those before it was gone, and all from where it was found again.
    assert!(count > BEFORE_A_MISS + 10, "{count}: {said}");
    assert!(!said.contains("Stopped"), "{said}");
    let warning = format!(
        "Warning: {count} places near where the object was lost have not been checked. \
         Some may be wrong."
    );
    assert_eq!(said.matches(&warning).count(), 1, "{said}");
}

#[test]
fn every_place_of_a_fast_object_is_to_check() {
    let folder = Folder::with_clip("fast");
    let said = folder.works(&with(&["--fit", "y=parabola", "--project", "a"]));
    let project = Project::open(&folder.0.join("a")).unwrap();
    // All but the click.
    let count = demo::FRAMES - 1;
    assert_eq!(project.to_check(0).len(), count);
    let warning = format!("Note: {FAST} Places that have not been checked: {count}.");
    assert_eq!(said.notes.matches(&warning).count(), 1, "{}", said.notes);
    assert!(said.results.contains(FAST), "{}", said.results);
    let all = said.notes + &said.results;
    assert!(!all.contains("was lost"), "{all}");
}

#[test]
fn places_near_a_loss_are_to_check_until_confirmed() {
    let folder = Folder::new("lost");
    write_rolling(&folder, "a.mkv", 20..40);
    let unsure = "Some may be wrong, and the uncertainty does not allow for that.";
    let ask = format!("Check the last {BEFORE_A_MISS} places before this. {unsure}");
    let warning = format!("Warning: The curve uses {BEFORE_A_MISS} unchecked places. {unsure}");
    let track = "track a.mkv --at 100,200 --fit x=line --project a";
    let all = folder.works(&track.split(' ').collect::<Vec<_>>());
    // Straight under the numbers, even if only the results are kept.
    assert!(
        all.results.ends_with(&format!("\n{warning}\n")),
        "{}",
        all.results
    );
    let said = all.notes;
    let mut after = said.lines().skip_while(|line| !line.starts_with("Stopped"));
    assert_eq!(after.nth(1), Some(ask.as_str()), "{said}");
    // Those places were just pointed out.
    assert!(!said.contains("near where the object was lost"), "{said}");

    let mut project = Project::open(&folder.0.join("a")).unwrap();
    project.confirm(0, &project.to_check(0));
    folder.save("b", &project);
    for (file, times) in [("a", 1), ("b", 0)] {
        let said = folder.works(&["export", file]);
        assert_eq!(
            said.notes.matches(&warning).count(),
            times,
            "{}",
            said.notes
        );
        let columns = said.results.matches(",\"Check this place\",").count();
        assert_eq!(columns, times, "{}", said.results);
    }
}

/// It is typed in the window, and wrong lengths are as wrong here.
#[test]
fn a_line_at_another_distance_is_said_of_every_result() {
    let folder = Folder::new("distance");
    let mut project = made_up(&["Ball"]);
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(100.0, 0.0),
        length: 1.0,
    });
    let mut save = |file: &str, distance, fit| {
        let hidden = false;
        let about = AboutLine { hidden, distance };
        project.set_part(AboutLine::KEY, &about).unwrap();
        project.objects[0].fit = fit;
        folder.save(file, &project);
    };
    let line = FitChoice {
        axis: Axis::X,
        model: Model::Line,
        between: None,
    };
    let (far, motion) = (2.5, 2.0);
    let nearer = Distance::Other { line: far, motion };
    save("no", nearer, None);
    save("no with a curve", nearer, Some(line));
    save("yes", Distance::Same, Some(line));
    let doubt = "Every length is too large: divide it by about 1.25.";
    let general = "nearer to the camera or further away";
    for (file, times) in [("no", 1), ("no with a curve", 1), ("yes", 0)] {
        let said = folder.works(&["export", file]);
        let csv = format!("{file}.csv");
        folder.works(&["export", file, "--csv", &csv]);
        for text in [&said.notes, &said.results, &folder.read(&csv)] {
            assert_eq!(text.matches(doubt).count(), times, "{file}: {text}");
            assert_eq!(text.contains(general), times == 1, "{file}: {text}");
        }
    }
}

#[test]
fn a_reader_may_stop_early() {
    let folder = Folder::new("pipe");
    folder.save("a", &made_up(&["Ball"]));
    let mut command = folder.command(&["export", "a"]);
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    drop((child.stdout.take(), child.stderr.take()));
    assert_eq!(child.wait().unwrap().code(), Some(0));
}

#[test]
fn axes_can_be_moved_and_tilted_and_time_slowed() {
    let folder = Folder::with_clip("axes");
    let more = "--end 9 --origin 80.3,400.6 --angle 90 --filmed-at 120 --csv a.csv --project a";
    folder.works(&with(&more.split(' ').collect::<Vec<_>>()));
    let table = folder.read("a.csv");
    assert_eq!(table.lines().count(), 11);
    let last = demo::FRAMES - 1;
    let slowed = last as f64 / demo::time(last) / 120.0;
    for (frame, line) in table.lines().skip(1).enumerate() {
        let cells: Vec<&str> = line.split(',').collect();
        let cell = |n: usize| cells[n].parse::<f64>().unwrap();
        // The x axis points up, and the y axis to the left.
        let moved = demo::place(demo::time(frame));
        let off = Point::new(cell(3), cell(5)).distance(Point::new(moved.y, -moved.x));
        assert!(off < 0.006, "frame {frame} is {off} m out");
        assert!((cell(2) - demo::time(frame) * slowed).abs() < 1e-4);
    }

    let said = folder.works(&["export", "a", "--csv", "b.csv"]);
    assert_eq!(said.results, "");
    assert!(said.notes.contains("Wrote b.csv"), "{}", said.notes);
    assert_eq!(folder.read("b.csv"), table);
}

#[test]
fn very_small_results_are_not_shown_as_zero() {
    let folder = Folder::new("small");
    let mut project = made_up(&["Cell"]);
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(100.0, 0.0),
        length: 1e-9,
    });
    project.objects[0].fit = Some(FitChoice {
        axis: Axis::X,
        model: Model::Line,
        between: None,
    });
    folder.save("a", &project);
    // 250 pixels a second.
    let said = folder.works(&["export", "a", "--csv", "a.csv"]).results;
    let speed = said.lines().find_map(|line| line.strip_prefix("  v = "));
    let speed = speed.unwrap();
    assert!(speed.starts_with("(2.5"), "{said}");
    assert!(speed.ends_with(") × 10⁻⁹ m/s"), "{said}");
}

/// Its height goes up and down twice in each swing, and a sine wave through it looks right.
#[test]
fn the_height_of_a_pendulum_sends_you_to_its_sideways_position() {
    const PERIOD: f64 = 1.6;
    let folder = Folder::new("swing");
    // A quarter of a radian to each side, on a string of 320 pixels.
    let bob = |k: u64| {
        let angle = 0.25 * (std::f64::consts::TAU * k as f64 / 30.0 / PERIOD).cos();
        Point::new(320.0 + 320.0 * angle.sin(), 60.0 + 320.0 * angle.cos())
    };
    let pose = |k| Pose {
        centre: bob(k),
        angle: 0.0,
    };
    let pictures = (0..90).map(|k| Scene::default().render(pose(k), k));
    let clip = folder.0.join("a.mkv");
    encode(&clip, 30.0, Codec::Lossless, None, pictures).unwrap();
    let start = bob(0);
    let at = format!("{:.0},{:.0}", start.x, start.y);
    let warning = "Warning: For the period of the swing, plot the sideways position (x). ";
    for (axis, period, times) in [("y", PERIOD / 2.0, 1), ("x", PERIOD, 0)] {
        let fit = format!("{axis}=sine");
        let track = [
            "track", "a.mkv", "--at", &at, "--fit", &fit, "--csv", "a.csv",
        ];
        let said = folder.works(&track);
        let found = said
            .results
            .lines()
            .find_map(|line| line.strip_prefix("  T = "));
        let found = found.unwrap().trim_start_matches('(');
        let end = found.find(|c: char| c != '.' && !c.is_ascii_digit());
        let found: f64 = found[..end.unwrap()].parse().unwrap();
        assert!((found - period).abs() < 0.01, "{axis}: {}", said.results);
        assert_eq!(said.notes.matches(warning).count(), times, "{}", said.notes);
        assert_eq!(folder.read("a.csv").matches(warning).count(), times);
        fs::remove_file(folder.0.join("a.csv")).unwrap();
    }
}
