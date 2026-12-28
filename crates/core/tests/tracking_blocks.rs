//! A drag on a block on a ramp follows the block's own rectangle, and one on a ball its circle.

#[allow(dead_code, reason = "only the damaged clips need all of it")]
mod made;

use made::clip;
use std::collections::BTreeSet;
use std::f64::consts::TAU;
use tracker_core::film::{Film, Shape, Track};
use tracker_core::follow::{Circle, Follower, Run, Target};
use tracker_core::geom::Point;
use tracker_core::project::{Clip, ClipRange, Mark, Project, TrackedObject};
use tracker_core::synth::{Noise, Pose, Scene, Slide};
use tracker_core::track::{Block, Object};
use tracker_core::video::{Codec, Frame, Picture, Stop, Video, encode};

/// How far off a place can be and still be on the same part, in radii of the circle drawn.
const NEAR: f64 = 0.25;

/// What a student draws on it.
fn drag(slide: &Slide) -> Target {
    let (off, radius) = slide.drag;
    Target {
        at: slide.at(0.0) + off,
        radius: Some(radius),
    }
}

/// The true corners in one picture, in the order that a [`Block`] gives them.
fn corners(slide: &Slide, k: usize) -> [Point; 4] {
    let real = Block {
        middle: Point::default(),
        half: slide.half,
        angle: slide.slope,
    };
    real.corners(slide.at(k as f64))
}

/// Follow it in a film, as the window and the command line do.
fn follow(slide: &Slide, name: &str) -> (made::Clip, Video, Project) {
    let file = clip(&format!("blocks-{name}.mp4"));
    let pictures = (0..slide.pictures).map(|k| slide.picture(k));
    encode(&file.0, 30.0, Codec::Mpeg4 { quality: 4 }, None, pictures).unwrap();
    let video = Video::open(&file.0).unwrap();
    let mut project = Project::new(Clip::of(&video));
    project.objects.push(TrackedObject::new("Block"));
    for step in Run::start(&video, 0, usize::MAX, drag(slide), 0).unwrap() {
        project.record(0, &step.unwrap());
    }
    (file, video, project)
}

#[test]
fn a_drag_on_a_block_follows_all_of_it() {
    let (mut right, mut all, mut listed, mut boxed) = (0, 0, 0, 0);
    for seed in 1000..1012 {
        let slide = Slide::new(seed);
        let (_file, video, project) = follow(&slide, &seed.to_string());
        let object = &project.objects[0];
        let from = drag(&slide).at;
        let to_check = project.to_check(0);
        all += video.frame_count();
        listed += to_check.len();
        // One that is small and stands out little may be followed in the circle.
        boxed += usize::from(object.block(0).is_some());
        for (frame, mark) in &object.marks {
            let moved = slide.at(*frame as f64) - slide.at(0.0);
            assert!(
                (mark.pixel - from).distance(moved) < NEAR * slide.drag.1,
                "{seed}: frame {frame}"
            );
            right += 1;
            // What is drawn is what is followed.
            let Some(block) = object.block(*frame) else {
                assert!(object.blocks.is_empty(), "{seed}: frame {frame}");
                continue;
            };
            let near = 0.2 * slide.half.y + 1.5;
            for (is, real) in block
                .corners(mark.pixel)
                .iter()
                .zip(corners(&slide, *frame))
            {
                assert!(
                    is.distance(real) < near,
                    "{seed}: frame {frame}, {is:?} {real:?}"
                );
            }
        }
    }
    println!("PASSMARK blocks: {right} of {all} places right (at least 97 %), {listed} to check");
    assert!(100 * right >= 97 * all, "{right} of {all}");
    assert!(boxed >= 11, "{boxed} of 12");
    // Few of the right places are put on the list to check.
    assert!(2 * listed < all, "{listed} of {all}");
}

/// Whether it may have slid is asked of the block alone. The wall and the ramp in the corners of
/// a circle round it stand still, and would say that it has.
#[test]
fn what_is_beside_the_block_puts_no_place_on_the_list() {
    let (_file, video, project) = follow(&Slide::new(1018), "beside");
    assert_eq!(project.objects[0].marks.len(), video.frame_count());
    assert_eq!(project.to_check(0).len(), 0);
}

/// However roughly the circle is drawn. A marking with four corners can be taken for a block.
#[test]
fn a_ball_is_followed_in_its_circle() {
    let mut boxed = Vec::new();
    for seed in 0..150 {
        let mut random = Noise::new(seed + 7000);
        let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
        let radius = within(6.0, 32.0);
        let scene = Scene {
            width: 260,
            height: 220,
            radius,
            background: [within(60.0, 110.0), 128.0, 128.0],
            ball: [within(150.0, 220.0), 128.0, 128.0],
            marking: [within(20.0, 220.0), 128.0, 128.0],
            texture: within(0.0, 20.0),
            noise: within(0.0, 4.0),
            ..Scene::default()
        };
        let centre = Point::new(130.0, 110.0);
        let smear = Point::new(within(0.0, 1.0) * radius, 0.0).rotated(within(0.0, TAU));
        let poses = [-0.5, -0.25, 0.0, 0.25, 0.5].map(|t| Pose {
            centre: centre + smear * t,
            angle: 0.4,
        });
        let first = scene.render_blurred(&poses, seed + 1);
        let circle = Circle::Drawn {
            centre: centre + Point::new(within(0.0, 0.3) * radius, 0.0).rotated(within(0.0, TAU)),
            radius: within(0.7, 1.4) * radius,
        };
        let (follower, _) = Follower::start_on(&first, 0.0, circle, 0).unwrap();
        if follower.block().is_some() {
            boxed.push(seed);
        }
    }
    println!(
        "PASSMARK balls taken for blocks: {} of 150 (at most 1)",
        boxed.len()
    );
    assert!(boxed.len() <= 1, "{boxed:?}");
}

/// One that the program found has a round outline, and the user has seen it.
#[test]
fn a_circle_that_was_found_stays_a_circle() {
    let slide = Slide::new(1000);
    let Target { at, radius } = drag(&slide);
    let first = slide.picture(0);
    let object = Object::sized(&first, at, radius.unwrap());
    let start = |circle| Follower::start_on(&first, 0.0, circle, 0).unwrap().0;
    assert_eq!(start(Circle::Found(object)).block(), None);
    let drawn = Circle::Drawn {
        centre: at,
        radius: object.radius,
    };
    assert!(start(drawn).block().is_some());
}

#[test]
fn the_outline_is_kept_with_the_place() {
    let (_file, video, project) = follow(&Slide::new(1001), "kept");
    let bytes = project.to_bytes().unwrap();
    let mut project = Project::from_bytes(&bytes).unwrap();
    let block = *project.objects[0].block(0).expect("a rectangle");

    // A place put by hand is not one that was followed.
    let by_hand = Mark::by_hand(video.time(5), Point::new(50.0, 60.0), 10.0);
    project.put(0, 5, by_hand);
    assert_eq!(project.objects[0].block(5), None);
    assert!(project.objects[0].block(6).is_some());

    // Files come from anywhere.
    let half = format!("{:?}", block.half.x);
    let text = String::from_utf8(project.to_bytes().unwrap()).unwrap();
    assert!(text.contains(&half));
    let why = Project::from_bytes(text.replace(&half, "1e9").as_bytes()).unwrap_err();
    assert!(why.to_string().contains("is impossible."), "{why}");
}

/// Projects from before this have no outlines, and those without a block are as they were.
#[test]
fn a_project_without_blocks_says_nothing_of_them() {
    let clip = Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 10,
        rate: 30.0,
    };
    let mut project = Project::new(clip);
    project.objects.push(TrackedObject::new("Ball"));
    let text = String::from_utf8_lossy(&project.to_bytes().unwrap()).into_owned();
    assert!(!text.contains("blocks"), "{text}");
}

/// The exported film shows the same outline as the window.
#[test]
fn the_film_shows_the_rectangle() {
    let slide = Slide::new(1004);
    let (_file, video, mut project) = follow(&slide, "film");
    let frame = 6;
    project.objects[0].marks.retain(|k, _| *k == frame);
    let object = &project.objects[0];
    let mark = object.marks[&frame];
    let sides = object.block(frame).unwrap().corners(mark.pixel);
    let only = ClipRange {
        start: frame,
        end: frame,
        step: 1.try_into().unwrap(),
    };
    let film = Film {
        tracks: vec![Track {
            object: 0,
            name: String::new(),
            colour: [0x20, 0xe0, 0x20],
            shape: Shape::Circle,
            trail: None,
        }],
        project,
        range: only,
        ring: [0xf2, 0xa9, 0x3b],
        axes: false,
        words: false,
        drawings: Vec::new(),
    };
    let to = clip("blocks-film-out.mp4");
    film.write(&video, &to.0, &Stop::default(), |_| {}).unwrap();
    let full = Picture::Rgba {
        max_width: usize::MAX,
    };
    let picture = |video: &Video, frame| -> Frame {
        video.frames(frame, full).unwrap().next().unwrap().unwrap()
    };
    let (plain, drawn) = (
        picture(&video, frame),
        picture(&Video::open(&to.0).unwrap(), 0),
    );
    // Orange is far more red than blue, and the film is grey.
    let orange: BTreeSet<(usize, usize)> = (0..drawn.width * drawn.height)
        .map(|n| (n % drawn.width, n / drawn.width))
        .filter(|(x, y)| {
            let at = 4 * (y * drawn.width + x);
            drawn.data[at] > drawn.data[at + 2].saturating_add(60)
        })
        .collect();
    assert_eq!((plain.width, plain.height), (drawn.width, drawn.height));
    let is_orange = |at: Point| {
        let (x, y) = (at.x as usize, at.y as usize);
        (y - 2..=y + 2).any(|y| (x - 2..=x + 2).any(|x| orange.contains(&(x, y))))
    };
    for k in 0..4 {
        let (from, to) = (sides[k], sides[(k + 1) % 4]);
        let there = (1..20).filter(|n| is_orange(from + (to - from) * (f64::from(*n) / 20.0)));
        assert!(there.count() >= 18, "side {k}");
    }
    // And no circle.
    let out = |n: i32| Point::new(mark.radius, 0.0).rotated(TAU * f64::from(n) / 24.0);
    let round = (0..24).filter(|n| is_orange(mark.pixel + out(*n))).count();
    assert!(round < 12, "{round}");
}
