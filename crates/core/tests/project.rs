//! Project files: what comes back, what is refused, and which video is theirs.

use serde_json::{Value, json};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use tracker_core::calibration::Scale;
use tracker_core::fit::Model;
use tracker_core::geom::{Cov2, Measured, Point};
use tracker_core::image::Yuv;
use tracker_core::motion::{
    Axes, Body, Forces, Law, ModelPlace, ModelTrack, Motion, MotionModel, Motions, Number, Start,
};
use tracker_core::project::{
    Axis, Clip, ClipRange, FitChoice, Mark, Project, ProjectError, TrackedObject,
};
use tracker_core::video::{Codec, Video, encode};

/// A folder of its own for each test, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("project-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn clip() -> Clip {
    Clip {
        name: "throw.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: 30.0,
    }
}

/// Two objects, one of them followed from two clicks, with every field in use.
fn full() -> Project {
    let mut project = Project {
        filmed_at: Some(240.0),
        range: Some(ClipRange {
            start: 2,
            end: 40,
            step: NonZeroUsize::new(2).unwrap(),
        }),
        time_origin: Some(0.1),
        objects: vec![TrackedObject::new("Ball"), TrackedObject::new("Trolley")],
        ..Project::new(clip())
    };
    project.calibration.origin = Some(Point::new(100.5, 400.0 / 3.0));
    for k in 2..12 {
        // Numbers with no short decimal form, which must come back exactly.
        let place = Point::new(100.0 + k as f64 / 3.0, 200.0 / k as f64);
        let mark = Mark {
            cov: Cov2::round(0.01 / k as f64),
            run: Some(u32::from(k > 6)),
            ..Mark::by_hand(k as f64 / 30.0, place, 14.0)
        };
        project.put(0, k, mark);
    }
    project.put(1, 5, Mark::by_hand(5.0 / 30.0, Point::new(1.0, 2.0), 9.0));
    let ball = &mut project.objects[0];
    ball.mass = Some(Measured::new(0.058, 0.0005));
    ball.missed = [12, 13].into();
    ball.left_out = [4].into();
    ball.fit = Some(FitChoice {
        axis: Axis::Y,
        model: Model::Parabola,
        between: Some((0.1, 0.3)),
    });
    let place = ModelPlace {
        time: 0.1,
        pixel: Point::new(100.0 / 3.0, 200.0),
    };
    project.motions.models = vec![model()];
    project.motions.tracks = vec![ModelTrack {
        name: "Ball".into(),
        places: [(3, place), (4, ModelPlace { time: 0.2, ..place })].into(),
        model: model(),
    }];
    project
}

/// Two bodies, one from an object and one with a typed start.
fn model() -> MotionModel {
    let body = |name: &str, start| Body {
        name: name.into(),
        formulas: ["-k*x".into(), "-m*g".into()],
        mass: None,
        start,
    };
    let typed = Start::Typed {
        place: ["1".into(), "0".into()],
        velocity: ["0".into(), "2*k".into()],
    };
    MotionModel {
        name: "Two balls".into(),
        numbers: vec![Number {
            name: "k".into(),
            value: 1.0 / 3.0,
        }],
        motion: Motion::Forces(Forces {
            axes: Axes::Polar,
            law: Law::Acceleration,
            bodies: vec![body("A", Start::Object("Ball".into())), body("B", typed)],
            between: Some("-k/d^2".into()),
        }),
        first: 2,
        last: 40,
    }
}

#[test]
fn a_project_comes_back_as_it_was_saved() {
    let folder = Folder::new("save");
    let file = folder.0.join("throw.json");
    let project = full();
    project.save(&file).unwrap();
    assert_eq!(Project::open(&file).unwrap(), project);
}

#[test]
fn only_a_real_file_beside_the_project_is_taken_for_its_video() {
    let folder = Folder::new("beside");
    let (file, video) = (folder.0.join("throw.json"), folder.0.join("throw.mp4"));
    let project = full();
    assert_eq!(project.video_beside(&file), None);
    std::fs::create_dir(&video).unwrap();
    assert_eq!(project.video_beside(&file), None);
    std::fs::remove_dir(&video).unwrap();
    std::fs::write(&video, "").unwrap();
    assert_eq!(project.video_beside(&file), Some(video.clone()));
    // A link can lead to another computer, and following it would contact that.
    #[cfg(unix)]
    {
        let elsewhere = folder.0.join("elsewhere.mp4");
        std::fs::rename(&video, &elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &video).unwrap();
        assert!(video.is_file());
        assert_eq!(project.video_beside(&file), None);
    }
}

fn written() -> Value {
    serde_json::from_slice(&full().to_bytes().unwrap()).unwrap()
}

fn read(value: &Value) -> Result<Project, ProjectError> {
    Project::from_bytes(value.to_string().as_bytes())
}

#[test]
fn a_file_without_the_optional_parts_still_opens() {
    let mut value = written();
    let top = value.as_object_mut().unwrap();
    for name in ["filmed_at", "range", "time_origin", "motions"] {
        assert!(top.remove(name).is_some(), "{name}");
    }
    for object in top["objects"].as_array_mut().unwrap() {
        let object = object.as_object_mut().unwrap();
        for name in ["mass", "missed", "left_out", "fit"] {
            assert!(object.remove(name).is_some(), "{name}");
        }
    }
    let calibration = value["calibration"].as_object_mut().unwrap();
    assert!(calibration.remove("origin").is_some());
    let project = read(&value).unwrap();
    assert_eq!(project.calibration.origin, None);
    assert_eq!(project.objects[0].marks, full().objects[0].marks);
    assert_eq!((project.range, project.time_origin), (None, None));
    assert_eq!(project.motions, Motions::default());
}

#[test]
fn a_newer_file_is_known_whatever_else_it_holds() {
    let newer = json!({"version": 2, "objects": "kept some other way"});
    assert!(matches!(read(&newer), Err(ProjectError::Newer)));
    for other in [json!({}), json!({"version": 1}), json!([1, 2]), json!(null)] {
        assert!(
            matches!(read(&other), Err(ProjectError::Damaged(_))),
            "{other}"
        );
    }
    assert_eq!(written()["version"], 1);
}

#[test]
fn a_huge_file_is_refused_without_reading_it_all() {
    let folder = Folder::new("huge");
    let file = folder.0.join("huge.json");
    // Mostly a hole, so it takes little room on the disk.
    let hole = std::fs::File::create(&file).unwrap();
    hole.set_len(1 << 29).unwrap();
    drop(hole);
    assert!(matches!(Project::open(&file), Err(ProjectError::TooLarge)));
}

#[test]
fn impossible_numbers_are_refused() {
    let mark = &written()["objects"][0]["marks"]["11"];
    let place = &written()["motions"]["tracks"][0]["places"]["4"];
    for (place, value) in [
        ("/clip/width", json!(0)),
        ("/clip/height", json!(100_000)),
        ("/clip/frames", json!(8)),
        ("/clip/rate", json!(-30.0)),
        ("/clip/rate", json!(1e308)),
        ("/filmed_at", json!(0.0)),
        ("/filmed_at", json!(1e-10)),
        ("/time_origin", json!(1e300)),
        ("/range/step", json!(0)),
        ("/range/start", json!(41)),
        ("/range/end", json!(60)),
        ("/objects/0/marks/7/cov/xx", json!(1e308)),
        ("/objects/0/marks/7/cov/yy", json!(-1.0)),
        ("/objects/0/marks/7/cov/xy", json!(1e308)),
        // More shared error than there is error.
        ("/objects/0/marks/7/cov/xy", json!(3e-6)),
        ("/objects/0/marks/7/pixel/x", json!(1e300)),
        ("/objects/0/marks/7/time", json!(-5.0)),
        // The same time as the frame before.
        ("/objects/0/marks/7/time", json!(6.0 / 30.0)),
        ("/objects/0/marks/11/time", json!(1e300)),
        ("/objects/0/marks/7/time", json!(null)),
        ("/objects/0/marks/7/run", json!(-1)),
        ("/objects/0/marks", json!({"18446744073709551615": mark})),
        ("/objects/0/marks", json!({"60": mark})),
        ("/objects/0/missed", json!([u64::MAX])),
        ("/objects/0/left_out", json!([60])),
        ("/objects/0/mass/value", json!(0.0)),
        ("/objects/0/mass/value", json!(1e300)),
        ("/objects/0/mass/sigma", json!(1e300)),
        ("/objects/0/fit/between", json!([0.3, 0.1])),
        ("/objects/0/fit/between", json!([0.3, 1e300])),
        ("/motions/models/0/last", json!(60)),
        ("/motions/models/0/first", json!(41)),
        ("/motions/models/0/numbers/0/value", json!(1e300)),
        ("/motions/models/0/numbers/0/name", json!("k\u{202e}")),
        ("/motions/models/0/name", json!("a".repeat(256))),
        (
            "/motions/models/0/motion/Forces/between",
            json!("1".repeat(1001)),
        ),
        (
            "/motions/models/0/motion/Forces/bodies/1/formulas/0",
            json!("1\n"),
        ),
        (
            "/motions/models/0/motion/Forces/bodies/0/start/Object",
            json!("\u{1b}"),
        ),
        ("/motions/models", json!(vec![model(); 51])),
        ("/motions/tracks/0/places/4/time", json!(0.1)),
        ("/motions/tracks/0/places/4/pixel/x", json!(1e300)),
        ("/motions/tracks/0/places", json!({"60": place})),
        ("/motions/tracks/0/model/last", json!(60)),
    ] {
        refuses(place, value);
    }
    assert!(read(&written()).is_ok());
}

fn refuses(place: &str, value: Value) {
    let mut changed = written();
    *changed.pointer_mut(place).expect(place) = value.clone();
    assert!(
        matches!(read(&changed), Err(ProjectError::Damaged(_))),
        "{place} = {value}"
    );
}

#[test]
fn unusual_but_real_numbers_are_kept() {
    for (rate, filmed_at, end, length, mass) in [
        // A bullet at a million frames a second, with atoms in metres.
        (30.0, 1e6, 0.4, 1e-12, 1e-27),
        // A plant over a month, one frame a day.
        (24.0, 1e-5, 2.6e6, 0.3, 0.05),
        // Planets, in metres and kilograms.
        (1e-5, 1e-5, 2.6e6, 1e15, 2e30),
    ] {
        let mut project = full();
        project.clip.rate = rate;
        project.filmed_at = Some(filmed_at);
        project.objects[0].mass = Some(Measured::new(mass, 0.01 * mass));
        project.put(0, 59, Mark::by_hand(end, Point::new(9.0, 9.0), 4.0));
        project.calibration.scale = Some(Scale::Line {
            a: Point::new(0.0, 0.0),
            b: Point::new(300.0, 0.0),
            length,
        });
        let again = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
        assert_eq!(again, project);
    }
}

#[test]
fn an_impossible_calibration_is_refused() {
    let corner = |x: f64| json!({"x": x, "y": 10.0});
    let line =
        |x: f64, length: f64| json!({"Line": {"a": corner(1.0), "b": corner(x), "length": length}});
    let rectangle = |x: f64, width: f64| {
        let corners = [corner(0.0), corner(9.0), corner(9.5), corner(x)];
        json!({"Rectangle": {"corners": corners, "width": width, "height": 1.0}})
    };
    for (place, value) in [
        ("/lens/centre/x", json!(1e300)),
        ("/lens/half_diagonal", json!(0.0)),
        ("/lens/half_diagonal", json!(-400.0)),
        ("/lens/half_diagonal", json!(1e300)),
        ("/lens/bulge", json!(1e300)),
        ("/origin/y", json!(-1e300)),
        ("/angle", json!(1e300)),
        ("/scale", line(100.0, 1e160)),
        ("/scale", line(100.0, 1e-160)),
        ("/scale", line(100.0, 0.0)),
        ("/scale", line(1e300, 1.0)),
        ("/scale", rectangle(1e300, 1.0)),
        ("/scale", rectangle(1.0, 1e160)),
        ("/scale", rectangle(1.0, -1.0)),
    ] {
        refuses(&format!("/calibration{place}"), value);
    }
    for scale in [line(100.0, 1.0), rectangle(1.0, 1.0)] {
        let mut changed = written();
        changed["calibration"]["scale"] = scale;
        assert!(read(&changed).is_ok());
    }
}

#[test]
fn a_project_that_could_not_be_opened_again_is_not_saved() {
    let folder = Folder::new("unsound");
    let file = folder.0.join("p.json");
    let mut project = full();
    project.save(&file).unwrap();
    let refused = |project: &Project| {
        assert!(matches!(project.save(&file), Err(ProjectError::Unsound(_))));
    };
    let mark = Mark::by_hand(f64::NAN, Point::new(1.0, 1.0), 5.0);
    project.objects[0].marks.insert(20, mark);
    refused(&project);
    let mut project = full();
    project.calibration.angle = f64::NAN;
    refused(&project);
    let mut project = full();
    project.calibration.unit = "m".repeat(200 << 20);
    refused(&project);
    // The last good one is still there.
    assert_eq!(Project::open(&file).unwrap(), full());
}

#[test]
fn a_long_clip_at_a_high_rate_opens_again() {
    // Two objects for twelve minutes at 240 frames a second.
    const FRAMES: usize = 12 * 60 * 240;
    let mut project = Project::new(Clip {
        frames: FRAMES,
        rate: 240.0,
        ..clip()
    });
    project.objects = vec![TrackedObject::new("A"), TrackedObject::new("B")];
    for object in &mut project.objects {
        for k in 0..FRAMES {
            let t = k as f64 / 240.0;
            let place = Point::new(300.0 + 200.0 * t.sin(), 200.0 + 100.0 * t.cos());
            let mark = Mark {
                cov: Cov2::round(0.01 + 0.001 * t.sin()),
                run: Some(0),
                ..Mark::by_hand(t, place, 14.0 + t.cos())
            };
            object.marks.insert(k, mark);
        }
    }
    let bytes = project.to_bytes().unwrap();
    println!("{} MB", bytes.len() >> 20);
    assert!(Project::from_bytes(&bytes).unwrap() == project);
}

#[test]
fn another_video_with_the_same_name_is_noticed() {
    let folder = Folder::new("other");
    let make = |name: &str, width: usize, height: usize, frames: usize, rate: f64| {
        let place = folder.0.join(name);
        std::fs::create_dir_all(&place).unwrap();
        let path = place.join("IMG_0001.mp4");
        let picture = Yuv::new(width, height, vec![90; Yuv::byte_len(width, height)]).unwrap();
        let pictures = std::iter::repeat_n(picture, frames);
        encode(&path, rate, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
        Video::open(&path).unwrap()
    };
    let clip = Clip::of(&make("mine", 64, 48, 5, 30.0));
    assert_eq!(clip.name, "IMG_0001.mp4");
    assert!(clip.check(&make("copy", 64, 48, 5, 30.0)).is_ok());
    for other in [
        make("longer", 64, 48, 6, 30.0),
        make("wider", 80, 48, 5, 30.0),
        make("taller", 64, 64, 5, 30.0),
        make("slower", 64, 48, 5, 15.0),
    ] {
        let why = clip.check(&other).unwrap_err().to_string();
        assert!(
            why.contains("IMG_0001.mp4 (64 x 48 pixels, 5 frames, 30 frames a second)"),
            "{why}"
        );
    }
}
