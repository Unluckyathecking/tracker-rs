//! From a clip to numbers and files, as the command line and the window do it.

use std::path::PathBuf;
use tracker_core::analysis::{Quantity, worded};
use tracker_core::calibration::Scale;
use tracker_core::demo;
use tracker_core::fit::Model;
use tracker_core::follow::{FollowError, GIVE_UP, Run, Target};
use tracker_core::geom::{Measured, Point};
use tracker_core::project::{Axis, FitChoice, Mark, Project, ProjectError};
use tracker_core::video::Video;

/// A folder of its own for each test, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("tracker-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn demo_project(folder: &Folder) -> (Video, Project) {
    let path = folder.0.join("throw.mp4");
    demo::write(&path).unwrap();
    let video = Video::open(&path).unwrap();
    let mut project = Project::new(&video);
    project.calibration.scale = Some(Scale::Line {
        a: demo::ROD.0,
        b: demo::ROD.1,
        length: 1.0,
    });
    (video, project)
}

fn click() -> Target {
    Target {
        at: demo::pixel(0.0) + Point::new(4.0, -3.0),
        radius: None,
    }
}

fn track(video: &Video, project: &mut Project, end: usize) {
    let (run, first) = Run::start(video, 0, end, click()).unwrap();
    project.marks.insert(0, first);
    for step in run {
        let step = step.unwrap();
        project.marks.insert(step.frame, step.found.unwrap());
    }
}

const HEIGHT: FitChoice = FitChoice {
    axis: Axis::Y,
    model: Model::Parabola,
    between: None,
};

#[test]
fn a_clip_becomes_a_graph_of_free_fall() {
    let folder = Folder::new("fall");
    let (video, mut project) = demo_project(&folder);
    track(&video, &mut project, usize::MAX);
    let analysis = project.analyse().unwrap();
    assert_eq!(analysis.rows.len(), demo::FRAMES);
    assert_eq!(analysis.unit, "m");
    assert!(analysis.notes.is_empty(), "{:?}", analysis.notes);
    for row in &analysis.rows {
        let truth = demo::place(demo::time(row.frame));
        let start = analysis.rows[0].state.position;
        let p = row.state.position;
        assert!((p.x.value - start.x.value - truth.x).abs() < 0.001);
        assert!((p.y.value - start.y.value - truth.y).abs() < 0.001);
        assert!(p.x.sigma > 0.0);
    }
    let g = analysis.fit(HEIGHT).unwrap().parameters[2];
    assert!((g.value + demo::G).abs() < 0.03, "{}", worded(g));
}

#[test]
fn slow_motion_is_put_back_to_life_speed() {
    let folder = Folder::new("slow");
    let (video, mut project) = demo_project(&folder);
    track(&video, &mut project, 20);
    assert_eq!(project.marks.len(), 21);
    let speed = |p: &Project| {
        p.analyse().unwrap().rows[10]
            .state
            .velocity
            .unwrap()
            .x
            .value
    };
    let before = speed(&project);
    project.filmed_at = Some(4.0 * project.rate);
    assert!((speed(&project) / before - 4.0).abs() < 1e-6);
}

#[test]
fn a_project_survives_saving_and_moves_with_its_video() {
    let folder = Folder::new("save");
    let (video, mut project) = demo_project(&folder);
    track(&video, &mut project, 5);
    project.fit = Some(HEIGHT);
    let file = folder.0.join("throw.json");
    project.save(&file).unwrap();
    assert_eq!(Project::open(&file).unwrap(), project);

    let moved = folder.0.join("elsewhere");
    std::fs::create_dir(&moved).unwrap();
    for name in ["throw.json", "throw.mp4"] {
        std::fs::rename(folder.0.join(name), moved.join(name)).unwrap();
    }
    let opened = Project::open(&moved.join("throw.json")).unwrap();
    assert_eq!(opened.video, moved.join("throw.mp4"));
}

#[test]
fn odd_project_files_are_refused_or_made_safe() {
    let folder = Folder::new("odd");
    let (_, project) = demo_project(&folder);
    let file = folder.0.join("p.json");
    std::fs::write(&file, "{\"version\": 1}").unwrap();
    assert!(matches!(
        Project::open(&file),
        Err(ProjectError::Damaged(_))
    ));

    let text = serde_json::to_string(&project).unwrap();
    std::fs::write(&file, text.replace("\"version\":1", "\"version\":99")).unwrap();
    assert!(matches!(Project::open(&file), Err(ProjectError::Newer)));

    // Windows would sign in to this machine if asked to look for the file.
    if cfg!(windows) {
        let mut shared = project;
        shared.video = r"\\far.example\share\a.mp4".into();
        shared.save(&file).unwrap();
        assert_eq!(Project::open(&file).unwrap().video, folder.0.join("a.mp4"));
    }
}

#[test]
fn clicks_that_cannot_work_say_why() {
    let folder = Folder::new("clicks");
    let (video, _) = demo_project(&folder);
    let outside = Target {
        at: Point::new(900.0, 10.0),
        radius: None,
    };
    assert!(matches!(
        Run::start(&video, 0, 10, outside),
        Err(FollowError::Outside)
    ));
}

#[test]
fn it_stops_soon_after_the_object_has_gone() {
    let folder = Folder::new("gone");
    let path = folder.0.join("gone.mp4");
    use tracker_core::synth::{Pose, Scene};
    use tracker_core::video::{Codec, encode};
    let pictures = (0..40).map(|k| {
        let x = if k < 10 {
            100.0 + 5.0 * k as f64
        } else {
            -500.0
        };
        let pose = Pose {
            centre: Point::new(x, 200.0),
            angle: 0.0,
        };
        Scene::default().render(pose, k)
    });
    encode(&path, 30.0, Codec::Lossless, None, pictures).unwrap();
    let video = Video::open(&path).unwrap();
    let target = Target {
        at: Point::new(100.0, 200.0),
        radius: None,
    };
    let (mut run, _) = Run::start(&video, 0, usize::MAX, target).unwrap();
    let steps: Vec<_> = run.by_ref().map(Result::unwrap).collect();
    assert!(run.gave_up());
    assert_eq!(steps.len(), 9 + GIVE_UP);
    assert!(steps.iter().all(|s| s.found.is_ok() == (s.frame < 10)));
}

/// Marks along a line, for the parts that need no video.
fn plain(video: &str, marks: impl IntoIterator<Item = (usize, Mark)>) -> Project {
    let text = format!(
        r#"{{"version":1,"video":"{video}","rate":30.0,"filmed_at":null,"window":7,"marks":{{}},"fit":null,
        "calibration":{{"lens":{{"centre":{{"x":320.0,"y":240.0}},"half_diagonal":400.0,"bulge":0.0}},
        "scale":null,"origin":{{"x":0.0,"y":480.0}},"angle":0.0,"unit":"m"}}}}"#
    );
    let mut project: Project = serde_json::from_str(&text).unwrap();
    project.marks = marks.into_iter().collect();
    project
}

fn mark(k: usize) -> Mark {
    Mark::by_hand(k as f64 / 30.0, Point::new(10.0 * k as f64, 100.0), 14.0)
}

#[test]
fn notes_warn_about_scale_gaps_and_growth() {
    let marks = [0, 1, 2, 5, 6].map(|k| {
        let grown = Mark {
            radius: 14.0 + k as f64,
            by_hand: false,
            ..mark(k)
        };
        (k, grown)
    });
    let notes = plain("a.mp4", marks).analyse().unwrap().notes.join(" ");
    assert!(notes.contains("in pixels"), "{notes}");
    assert!(notes.contains("2 frames"), "{notes}");
    assert!(notes.contains("43 %"), "{notes}");
    assert!(plain("a.mp4", []).analyse().unwrap().notes.is_empty());
}

#[test]
fn a_table_has_a_line_for_each_mark() {
    let mut project = plain("a.mp4", (0..2).map(|k| (k, mark(k))));
    project.calibration.unit = "a,\"b".into();
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(100.0, 0.0),
        length: 1.0,
    });
    let csv = project.analyse().unwrap().csv();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[0].starts_with("frame,video time (s),t (s),\"x (a,\"\"b)\","));
    // Two points give a position but no speed.
    assert!(lines[2].starts_with("1,0.03333333333333333,0.03333333333333333,0.1,"));
    assert!(lines[2].ends_with(",,,,,,,,,,,,,yes"), "{}", lines[2]);
}

#[test]
fn values_are_worded_to_the_digits_they_deserve() {
    assert_eq!(worded(Measured::new(-9.81234, 0.01)), "-9.812 ± 0.020");
    assert_eq!(worded(Measured::new(1234.5, 60.0)), "1234 ± 118");
    assert_eq!(worded(Measured::new(1.5, 0.0)), "1.5000");
    assert_eq!(Quantity::Ay.unit("m"), "m/s^2");
}
