//! A circle that holds more than the object can stay with the rest and slide along the object.
//! The places where that may be so are to be checked, and ordinary motions are left alone.

use std::f64::consts::TAU;
use tracker_core::follow::{Circle, Follower, Run, Step, Target};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::{Clip, Project, Reason, TrackedObject};
use tracker_core::synth::{Noise, Pose, Ramp, Scene, Slide};
use tracker_core::track::{Hold, Object, Tracker};
use tracker_core::video::{Codec, Video, encode};

/// How far off a place can be and still be on the same part, in radii.
const NEAR: f64 = 0.25;

const SMALL: (f64, f64) = (8.0, 20.0);
const LARGE: (f64, f64) = (30.0, 45.0);

/// Follow the block in a film, as the window and the command line do. A drag finds the block's
/// rectangle, which does not slide, so `is_round` keeps to the circle as for one the program
/// could not find.
fn slide(ramp: &Ramp, name: &str, seed: u64, is_round: bool) -> Project {
    let file = format!("tracker-slid-{}-{name}-{seed}.mkv", std::process::id());
    let path = std::env::temp_dir().join(file);
    let pictures = ramp.pictures(seed);
    let (centre, radius) = (ramp.at(0.0), ramp.radius);
    let circle = if is_round {
        Circle::Found(Object::sized(&pictures[0], centre, radius))
    } else {
        Circle::Drawn { centre, radius }
    };
    encode(&path, 30.0, Codec::Lossless, None, pictures).unwrap();
    let video = Video::open(&path).unwrap();
    let mut project = Project::new(Clip::of(&video));
    project.objects.push(TrackedObject::new("Block"));
    for step in Run::start_on(&video, 0, usize::MAX, circle, 0).unwrap() {
        project.record(0, &step.unwrap());
    }
    std::fs::remove_file(&path).unwrap();
    project
}

/// Wrong places in twelve films, those of them that are not to be checked, and all places.
fn count(name: &str, sizes: (f64, f64), is_round: bool) -> (usize, usize, usize) {
    let (mut wrong, mut silent, mut all) = (0, 0, 0);
    for seed in 0..12 {
        let ramp = Ramp::new(seed, sizes, false);
        let project = slide(&ramp, &format!("{name}-{is_round}"), seed, is_round);
        let to_check = project.to_check(0);
        for (frame, mark) in &project.objects[0].marks {
            let off = mark.pixel.distance(ramp.at(*frame as f64)) / ramp.radius;
            wrong += usize::from(off >= NEAR);
            silent += usize::from(off >= NEAR && !to_check.contains(frame));
            all += 1;
        }
    }
    (wrong, silent, all)
}

/// The hand and the ramp match so well that the circle stays with them.
#[test]
fn every_place_that_has_slid_along_the_block_is_to_be_checked() {
    for (name, sizes) in [("small", SMALL), ("large", LARGE)] {
        let (wrong, silent, _) = count(name, sizes, true);
        println!("PASSMARK slid along a {name} block: {wrong} places, {silent} not to check");
        assert!(wrong > 0, "nothing was put to the test");
        assert_eq!(silent, 0, "{name}");
    }
}

/// The same films, with the outline that a drag gives.
#[test]
fn hardly_any_place_slides_along_the_block_after_a_drag() {
    for (name, sizes) in [("small", SMALL), ("large", LARGE)] {
        let (round, ..) = count(&format!("round-{name}"), sizes, true);
        let (wrong, silent, all) = count(name, sizes, false);
        println!("PASSMARK dragged {name} block: {wrong} of {all} wrong, {round} with a circle");
        assert!(4 * wrong < round, "{name}: {wrong}, {round} with a circle");
        assert_eq!(silent, 0, "{name}");
    }
}

/// Whether the circle is said to have slid.
fn is_told(mut pictures: impl Iterator<Item = Yuv>, at: Point, radius: f64) -> bool {
    let first = pictures.next().unwrap();
    let object = Object::sized(&first, at, radius);
    let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
    pictures.zip(1..).any(|(picture, k)| {
        let found = tracker.step(picture, f64::from(k) / 30.0);
        found.is_ok() && tracker.hold() == Hold::Slid
    })
}

/// Where a ball is in picture `k`, in radii.
type Motion = fn(f64) -> Point;

#[test]
fn hardly_any_ordinary_motion_is_told() {
    let motions: [(&str, Motion); 4] = [
        ("falling", |k| Point::new(6.0, 1.8 + 0.03 * k * k)),
        ("thrown", |k| {
            Point::new(2.0 + 0.5 * k, 6.0 - 0.7 * k + 0.04 * k * k)
        }),
        ("swinging", |k| {
            let angle = 0.7 * (0.35 * k).cos();
            Point::new(6.0 + 5.0 * angle.sin(), 1.0 + 5.0 * angle.cos())
        }),
        ("resting, then moving", |k| {
            Point::new(2.0 + 0.04 * (k - 5.0).max(0.0).powi(2), 4.0)
        }),
    ];
    let mut told = Vec::new();
    for seed in 0..10 {
        let mut random = Noise::new(seed + 500);
        let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
        let radius = within(8.0, 30.0);
        let scene = Scene {
            width: 2 * (6.0 * radius) as usize,
            height: 2 * (4.5 * radius) as usize,
            radius,
            marking: [within(60.0, 200.0), 128.0, 128.0],
            noise: within(0.5, 3.0),
            ..Scene::default()
        };
        // As a student draws it.
        let (size, turn) = (within(0.85, 1.15), within(0.0, TAU));
        for (name, motion) in motions {
            let pictures = (0..14).map(|k| {
                let centre = motion(k as f64) * radius;
                scene.render(
                    Pose {
                        centre,
                        angle: turn,
                    },
                    seed * 100 + k,
                )
            });
            if is_told(pictures, motion(0.0) * radius, size * radius) {
                told.push(format!("{name} {seed}"));
            }
        }
        // A trolley that fits in the circle, let go by a hand.
        let ramp = Ramp::new(seed, (20.0, 30.0), true);
        if is_told(ramp.pictures(seed).into_iter(), ramp.at(0.0), ramp.radius) {
            told.push(format!("rolling {seed}"));
        }
    }
    println!(
        "PASSMARK slid, ordinary scenes: {} of 50 told (at most 2)",
        told.len()
    );
    assert!(told.len() <= 2, "{told:?}");
}

/// A finger that lets go of a ball changes what is beside it. Its outline shows only in colour,
/// as that of a tennis ball over a light floor.
#[test]
fn a_hand_that_lets_go_of_a_ball_is_no_slide() {
    let scene = Scene {
        width: 400,
        height: 300,
        radius: 40.0,
        ball: [150.0, 112.0, 128.0],
        marking: [60.0, 112.0, 128.0],
        background: [150.0, 128.0, 128.0],
        noise: 1.0,
        ..Scene::default()
    };
    let at = |k: f64| Point::new(200.0, 150.0 + 0.1 * k * k);
    let pictures = (0..10).map(|k| {
        let centre = at(k as f64);
        let mut picture = scene.render(Pose { centre, angle: 0.4 }, k);
        let open = 5 * k as usize;
        for row in 138..162 {
            for column in 60..168 - open {
                picture.data[row * scene.width + column] = 90;
            }
        }
        picture
    });
    assert!(!is_told(pictures, at(0.0), scene.radius));
}

/// The reason is kept with the project, and goes with the last place it was given for.
#[test]
fn the_reason_is_told_until_the_block_is_followed_again() {
    let seeds = 0..12;
    let mut slides = seeds.map(|seed| slide(&Ramp::new(seed, LARGE, false), "reason", seed, true));
    let slid = slides.find(|project| project.objects[0].may_have_slid);
    let project = slid.expect("one that slides");
    let mut project = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
    assert_eq!(project.objects[0].reason(), Reason::Slid);
    assert!(!Reason::Slid.is_advice());
    let words = Reason::Slid.of_run().unwrap();
    let table = project.analyse(&project.objects[0]).unwrap();
    assert!(table.about_uncertainties().contains(words));

    let ramp = Ramp::new(0, LARGE, true);
    let first = ramp.pictures(0).remove(0);
    let run = project.objects[0].next_run();
    let circle = Target {
        at: ramp.at(0.0),
        radius: Some(ramp.radius),
    };
    let (_, mark) = Follower::start(&first, 0.0, circle, run).unwrap();
    let click = Step {
        frame: 0,
        found: Ok(mark),
        end: project.clip.frames - 1,
        picture: first,
        slid: None,
        block: None,
    };
    project.record(0, &click);
    assert!(project.to_check(0).is_empty() && !project.objects[0].may_have_slid);
}

/// Dark rods stand behind a dark ball, which then leaves between two pictures. The rods look
/// enough like what was drawn round, and they stay.
#[test]
fn a_circle_does_not_stay_with_what_stood_behind_the_ball() {
    const BALL: f64 = 14.0;
    let scene = Scene {
        ball: [30.0, 128.0, 128.0],
        marking: [30.0, 128.0, 128.0],
        background: [60.0, 128.0, 128.0],
        noise: 2.0,
        ..Scene::default()
    };
    let picture = |centre: Point, rod: usize, seed| {
        let mut image = scene.render(Pose { centre, angle: 0.0 }, seed);
        for y in 120..300 {
            for x in (180..240).filter(|x| (x / rod).is_multiple_of(2)) {
                let place = Point::new(x as f64 + 0.5, y as f64 + 0.5);
                if place.distance(centre) > BALL {
                    image.data[y * image.width + x] = 20;
                }
            }
        }
        image
    };
    for (rod, x) in [(10, 210.0), (16, 224.0)] {
        for speed in [35.0, 60.0] {
            let start = Point::new(x, 200.0);
            let first = picture(start, rod, 0);
            let object = Object::sized(&first, start, 22.0);
            let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
            for k in 1..5 {
                let ball = start + Point::new(speed * k as f64, 0.0);
                if let Ok(fix) = tracker.step(picture(ball, rod, k), k as f64 / 30.0) {
                    let off = fix.centre.distance(ball);
                    assert!(off < BALL / 2.0, "rods {rod}, {speed} px: {off:.0} px off");
                }
            }
        }
    }
}

/// A picture in other light. What gets brighter than white is white.
fn lit(mut image: Yuv, light: f64) -> Yuv {
    let brightness = image.width * image.height;
    for value in &mut image.data[..brightness] {
        *value = (f64::from(*value) * light).round().min(255.0) as u8;
    }
    image
}

/// A camera sets its exposure and lamps flicker. That changes the inside of the outline as
/// much as something else there would.
#[test]
fn a_change_of_light_is_no_reason_to_give_up() {
    let lights = [1.0, 0.7, 1.05, 0.65, 1.0, 1.4, 1.4, 0.9];
    let near = |name: &str, found: Result<Point, _>, true_place: Point, radius: f64| {
        let place = found.unwrap_or_else(|why: tracker_core::track::Miss| panic!("{name}: {why}"));
        assert!(place.distance(true_place) < NEAR * radius, "{name}");
    };
    // The first is white in the brightest light. Neither moves enough to be known by it.
    for grey in [210.0, 60.0] {
        let scene = Scene {
            ball: [grey, 128.0, 128.0],
            marking: [grey, 128.0, 128.0],
            background: [120.0, 128.0, 128.0],
            noise: 2.0,
            ..Scene::default()
        };
        let centre = Point::new(150.0, 150.0);
        let picture = |k: usize| scene.render(Pose { centre, angle: 0.0 }, k as u64);
        let object = Object::sized(&picture(0), centre, scene.radius);
        let mut tracker = Tracker::new(&picture(0), object, 0.0).unwrap();
        for (k, light) in lights.into_iter().enumerate().skip(1) {
            let found = tracker.step(lit(picture(k), light), k as f64 / 30.0);
            let name = format!("ball {grey}, {k}");
            near(&name, found.map(|fix| fix.centre), centre, scene.radius);
        }
    }
    for seed in [1000, 1001, 1002] {
        let slide = Slide::new(seed);
        let (off, radius) = slide.drag;
        let circle = Circle::Drawn {
            centre: slide.at(0.0) + off,
            radius,
        };
        let (mut follower, _) = Follower::start_on(&slide.picture(0), 0.0, circle, 0).unwrap();
        assert!(follower.block().is_some(), "{seed}");
        for (k, light) in lights.into_iter().enumerate().skip(1) {
            let found = follower.step(lit(slide.picture(k), light), k as f64 / 30.0);
            let true_place = slide.at(k as f64) + off;
            let name = format!("block {seed}, {k}");
            near(&name, found.map(|mark| mark.pixel), true_place, radius);
        }
    }
}

/// Light from a lamp on the right, and the bands that a rolling shutter makes of a flicker.
#[test]
fn uneven_light_is_no_reason_to_give_up() {
    let scene = Scene {
        ball: [100.0, 128.0, 128.0],
        marking: [100.0, 128.0, 128.0],
        background: [130.0, 128.0, 128.0],
        noise: 2.0,
        ..Scene::default()
    };
    let centre = Point::new(150.0, 150.0);
    let from_right = |k: usize, x: f64, _: f64| 1.0 + 0.0006 * x * [0.0, 1.0, -1.0][k % 3];
    let bands = |k: usize, _: f64, y: f64| 1.0 + 0.12 * (TAU * (y / 250.0 - 0.37 * k as f64)).sin();
    type Light<'a> = &'a dyn Fn(usize, f64, f64) -> f64;
    let lights: [(&str, Light); 2] = [("from the right", &from_right), ("bands", &bands)];
    for (name, light) in lights {
        let picture = |k: usize| {
            let mut image = scene.render(Pose { centre, angle: 0.0 }, k as u64);
            for n in 0..image.width * image.height {
                let light = light(k, (n % image.width) as f64, (n / image.width) as f64);
                image.data[n] = (f64::from(image.data[n]) * light).round().min(255.0) as u8;
            }
            image
        };
        let object = Object::sized(&picture(0), centre, scene.radius);
        let mut tracker = Tracker::new(&picture(0), object, 0.0).unwrap();
        for k in 1..12 {
            let fix = tracker.step(picture(k), k as f64 / 30.0);
            let fix = fix.unwrap_or_else(|why| panic!("{name}, {k}: {why}"));
            assert!(
                fix.centre.distance(centre) < NEAR * scene.radius,
                "{name}, {k}"
            );
        }
    }
}
