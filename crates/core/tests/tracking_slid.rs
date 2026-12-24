//! A circle that holds more than the object can stay with the rest and slide along the object.
//! From which frame that may be so, what is said of it, and for how long.

mod ramp;

use ramp::{LARGE, Scene, scene};
use tracker_core::analysis::Analysis;
use tracker_core::fit::{Doubt, Model};
use tracker_core::follow::{Run, Step, Target};
use tracker_core::geom::{Cov2, Point};
use tracker_core::image::Yuv;
use tracker_core::project::{Axis, Clip, ClipRange, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::{self, Pose};
use tracker_core::track::{Hold, Miss, Object, Tracker};
use tracker_core::video::{Codec, Video, encode};

const SMALL: (f64, f64) = (8.0, 20.0);

/// How far off a place can be and still be on the same part, in radii.
const NEAR: f64 = 0.25;

/// The block followed until it nears the edge of the picture.
struct Slide {
    /// How far off each place is, in radii, by picture.
    off: Vec<(usize, f64)>,
    /// The first picture from which the circle may have slid.
    from: Option<usize>,
    misses: usize,
}

fn slide(scene: &Scene, seed: u64) -> Slide {
    let mut pictures = scene.pictures(seed).into_iter().enumerate();
    let (_, first) = pictures.next().unwrap();
    let object = Object::sized(&first, scene.at(0.0), scene.radius);
    let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
    let (mut off, mut unsure, mut misses) = (Vec::new(), None, 0);
    for (k, picture) in pictures {
        match tracker.step(picture, k as f64 / 30.0) {
            Ok(fix) => off.push((k, fix.centre.distance(scene.at(k as f64)) / scene.radius)),
            Err(_) => misses += 1,
        }
        unsure = match tracker.hold() {
            Hold::Firm => None,
            Hold::Unsure | Hold::Slid => unsure.or(Some(k)),
        };
    }
    Slide {
        off,
        from: unsure.filter(|_| tracker.hold() == Hold::Slid),
        misses,
    }
}

/// The hand and the ramp match so well that the circle stays with them.
#[test]
fn no_place_is_off_the_block_before_the_frame_that_is_named() {
    for (sizes, coloured) in [(SMALL, false), (SMALL, true), (LARGE, false)] {
        let (mut wrong, mut good) = (0, 0);
        for seed in 0..12 {
            let Slide { off, from, .. } = slide(&scene(seed, sizes, false, coloured), seed);
            let name = format!("sizes {sizes:?}, coloured {coloured}, seed {seed}");
            for (k, off) in off {
                let is_named = from.is_some_and(|from| k >= from);
                assert!(off < NEAR || is_named, "{name}: {off:.2} radii off at {k}");
                wrong += usize::from(off >= NEAR);
                good += usize::from(off < NEAR && is_named);
            }
        }
        println!("PASSMARK slid, {sizes:?}, coloured {coloured}: {wrong} wrong, {good} good named");
        assert!(wrong > 0, "nothing was put to the test");
    }
}

/// With the whole block inside, it says more than what is around it.
#[test]
fn a_block_that_fits_in_the_circle_is_followed_out_of_the_hand_in_silence() {
    for coloured in [false, true] {
        let slides = (0..12).map(|seed| slide(&scene(seed, (20.0, 30.0), true, coloured), seed));
        let quiet = slides.filter(|slide| slide.from.is_none() && slide.misses == 0);
        let quiet = quiet.inspect(|slide| assert!(slide.off.iter().all(|(_, off)| *off < NEAR)));
        let quiet = quiet.count();
        assert!(quiet >= 10, "coloured {coloured}: {quiet} of 12");
    }
}

#[test]
fn nothing_is_said_of_a_ball_that_fills_its_circle() {
    for (radius, marking) in [(8.0, 200.0), (14.0, 60.0), (40.0, 200.0), (40.0, 60.0)] {
        let ball = synth::Scene {
            radius,
            marking: [marking, 128.0, 128.0],
            noise: 2.0,
            ..synth::Scene::default()
        };
        let at = |k: u64| Point::new(150.0 + 0.2 * radius * k as f64, 200.0);
        let picture = |k: u64| {
            let centre = at(k);
            ball.render(Pose { centre, angle: 0.4 }, k + 1)
        };
        for size in [0.85, 1.0, 1.15] {
            let object = Object::sized(&picture(0), at(0), size * radius);
            let mut tracker = Tracker::new(&picture(0), object, 0.0).unwrap();
            for k in 1..12 {
                let found = tracker.step(picture(k), k as f64 / 30.0);
                let name = format!("radius {radius}, size {size}, {k}: {found:?}");
                assert_eq!(tracker.hold(), Hold::Firm, "{name}");
            }
        }
    }
}

/// From a film to the frame that is named, and nothing is taken away for it.
#[test]
fn a_run_names_the_frame_and_keeps_every_place() {
    let folder = std::env::temp_dir().join(format!("tracker-slid-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut told = 0;
    for seed in 0..4 {
        let scene = scene(seed, LARGE, false, false);
        let path = folder.join(format!("{seed}.mkv"));
        encode(&path, 30.0, Codec::Lossless, None, scene.pictures(seed)).unwrap();
        let video = Video::open(&path).unwrap();
        let mut project = Project::new(Clip::of(&video));
        project.objects.push(TrackedObject::new("Block"));
        let target = Target {
            at: scene.at(0.0),
            radius: Some(scene.radius),
        };
        let (mut from, mut places) = (None, 0);
        for step in Run::start(&video, 0, usize::MAX, target, 0).unwrap() {
            let step = step.unwrap();
            assert!(from.is_none() || step.slid == from, "it does not change");
            from = step.slid;
            places += usize::from(step.found.is_ok());
            project.record(0, &step);
        }
        assert_eq!(slid(&project), from, "{seed}");
        let marks = &project.objects[0].marks;
        assert_eq!(marks.len(), places);
        for (frame, mark) in marks {
            let off = mark.pixel.distance(scene.at(*frame as f64)) / scene.radius;
            let is_named = from.is_some_and(|from| *frame >= from);
            assert!(
                off < NEAR || is_named,
                "{seed}: {off:.2} radii off at {frame}"
            );
        }
        told += usize::from(from.is_some());
    }
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(told > 0);
}

const FRAMES: usize = 60;

/// The frame that is named beside the results.
fn slid(project: &Project) -> Option<usize> {
    let analysis = project.analyse(&project.objects[0]).unwrap();
    assert_eq!(analysis.table().doubts(), analysis.doubts);
    named(&analysis)
}

fn named(analysis: &Analysis) -> Option<usize> {
    let mut frames = analysis.doubts.iter().filter_map(|doubt| match doubt {
        Doubt::MayHaveSlid { from } => Some(*from),
        _ => None,
    });
    let first = frames.next();
    assert_eq!(frames.next(), None, "it is said once");
    first
}

fn by_hand(frame: usize) -> Mark {
    let k = frame as f64;
    let place = Point::new(50.0 + 5.0 * k + 0.05 * (2.4 * k).sin(), 90.0);
    Mark::by_hand(frame as f64 / 30.0, place, 6.0)
}

/// Click in the first of these frames and follow. From frame `slid` on the circle may have
/// slid, which is known two frames later.
fn follow(project: &mut Project, frames: std::ops::Range<usize>, slid: Option<usize>) {
    let run = project.objects[0].next_run();
    for frame in frames.clone() {
        let sigma = if frame == frames.start { 0.0 } else { 0.05 };
        let step = Step {
            frame,
            found: Ok(Mark {
                cov: Cov2::round(sigma),
                run: Some(run),
                ..by_hand(frame)
            }),
            end: frames.end - 1,
            picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
            slid: slid.filter(|from| frame >= from + 2),
        };
        project.record(0, &step);
    }
}

fn followed(slid: Option<usize>) -> Project {
    let mut project = Project::new(Clip {
        name: "block.mp4".into(),
        width: 640,
        height: 480,
        frames: FRAMES,
        rate: 30.0,
    });
    project.objects.push(TrackedObject::new("Block"));
    follow(&mut project, 0..40, slid);
    project
}

#[test]
fn it_is_a_warning_about_the_object_that_asks_for_no_single_place() {
    assert_eq!(slid(&followed(None)), None);
    let project = followed(Some(12));
    assert_eq!(slid(&project), Some(12));
    assert!(project.to_check(0).is_empty());
    let doubt = Doubt::MayHaveSlid { from: 12 };
    assert!(doubt.is_warning() && doubt.is_about_object());
    assert_eq!(
        doubt.to_string(),
        "From frame 12 the circle may have slid along the object. Check that it stays on the same part."
    );
    // A curve says it too, and first.
    let choice = FitChoice {
        axis: Axis::X,
        model: Model::Line,
        between: None,
    };
    let analysis = project.analyse(&project.objects[0]).unwrap();
    let fit = analysis.fit(choice).unwrap();
    assert_eq!(fit.doubts.first(), Some(&doubt));
}

#[test]
fn it_is_known_again_when_the_project_is_opened() {
    let project = followed(Some(12));
    let opened = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
    assert_eq!(opened, project);
    assert_eq!(slid(&opened), Some(12));
}

/// It names the first place that it is about and that is still in use.
#[test]
fn it_goes_with_the_places_that_it_is_about() {
    let mut project = followed(Some(12));
    project.put(0, 12, by_hand(12));
    project.objects[0].left_out = [13].into();
    assert_eq!(slid(&project), Some(14));
    let part = |start, end| {
        Some(ClipRange {
            start,
            end,
            step: std::num::NonZeroUsize::MIN,
        })
    };
    project.range = part(20, 30);
    assert_eq!(slid(&project), Some(20));
    project.range = part(0, 11);
    assert_eq!(slid(&project), None);
    project.range = None;
    for frame in 12..40 {
        project.put(0, frame, by_hand(frame));
    }
    assert_eq!(slid(&project), None);
}

#[test]
fn a_new_click_settles_only_what_it_replaces() {
    // From before the frame that was named.
    let mut project = followed(Some(12));
    follow(&mut project, 5..40, None);
    assert_eq!(slid(&project), None);
    // From after it.
    let mut project = followed(Some(12));
    follow(&mut project, 20..40, None);
    assert_eq!(slid(&project), Some(12));
    // One that stops short leaves old places beyond its end.
    let mut project = followed(Some(12));
    follow(&mut project, 5..30, None);
    assert_eq!(slid(&project), Some(30));
    // Once its places are gone, a run can have the same number as one before it.
    let mut project = followed(Some(12));
    project.objects[0].marks.clear();
    follow(&mut project, 0..40, None);
    assert_eq!(slid(&project), None);
    // Both may have slid.
    let mut project = followed(Some(12));
    follow(&mut project, 20..40, Some(25));
    assert_eq!(slid(&project), Some(12));
}

#[test]
fn a_miss_names_nothing() {
    let mut project = followed(None);
    let step = Step {
        frame: 40,
        found: Err(Miss::Unlike),
        end: 41,
        picture: Yuv::new(2, 2, vec![0; 6]).unwrap(),
        slid: Some(38),
    };
    project.record(0, &step);
    assert_eq!(slid(&project), None);
}
