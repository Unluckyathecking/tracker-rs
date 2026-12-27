//! A tilted camera, and a lens that bends the picture.

use super::*;
use filmed::{BOARD, Camera, Lens};

/// The made-up clips that the core tests the corrections with.
#[allow(dead_code, reason = "this needs only some of it")]
#[path = "../../../core/tests/filmed/mod.rs"]
mod filmed;

const CAMERA: Camera = Camera {
    aside: 30.0,
    above: 20.0,
    before: 0.0,
    lens: Lens::Bulging(-0.2),
    board: BOARD,
};

fn listed(points: &[Point]) -> String {
    let points = points.iter().map(|p| format!("{:.1},{:.1}", p.x, p.y));
    points.collect::<Vec<_>>().join(",")
}

/// The number after `name = `.
fn result(said: &Said, name: &str) -> f64 {
    let line = said.results.lines().find(|line| line.contains(name));
    let line = line.unwrap_or_else(|| panic!("no {name} in {}", said.results));
    let value = line
        .split('=')
        .nth(1)
        .unwrap()
        .trim_start_matches([' ', '(']);
    let digits = value.find(|c: char| !"-.0123456789".contains(c));
    value[..digits.unwrap()].parse().unwrap()
}

#[test]
fn a_rectangle_and_an_edge_give_the_real_fall() {
    let folder = Folder::new("camera");
    CAMERA.film(&folder.0.join("wall.mp4"), 78);
    let at = listed(&[CAMERA.see_ball(0.0)]);
    let [a, b, c, d] = CAMERA.corners();
    let line = format!("{}=1.2m", listed(&[a, b]));
    // Not in order around it.
    let rectangle = format!("{}={}x{}m", listed(&[c, a, d, b]), BOARD.0, BOARD.1);
    let edge = listed(&CAMERA.edge());
    let track = ["track", "wall.mp4", "--at", &at, "--fit", "y=parabola"];
    let run = |more: &[&str]| folder.works(&[&track[..], more].concat());

    let plain = run(&["--scale", &line]);
    let both = [
        "--rectangle",
        &rectangle,
        "--straight-edge",
        &edge,
        "--project",
        "a.motion",
    ];
    let corrected = run(&both);
    let off = |said: &Said| (result(said, "a =").abs() / filmed::G - 1.0).abs();
    assert!(off(&plain) > 0.04, "{}", plain.results);
    assert!(off(&corrected) < 0.01, "{}", corrected.results);
    assert!(
        corrected.notes.contains("flat surface of the rectangle"),
        "{}",
        corrected.notes
    );
    let calibration = Project::open(&folder.0.join("a.motion"))
        .unwrap()
        .calibration;
    assert!(calibration.has_rectangle() && calibration.edge.len() == 7);
    assert_eq!(calibration.unit, "m");
}

/// Seen from aside and above, its right side is the lowest in the picture.
#[test]
fn corners_in_order_are_kept_and_the_width_is_told() {
    let folder = Folder::with_clip("camera-order");
    let said = |corners: &str, size: &str| {
        let project = format!("{size}.motion");
        let rectangle = format!("{corners}={size}m");
        let track = ["track", CLIP, "--at", "80,400"];
        let more = ["--rectangle", &rectangle, "--project", &project];
        let said = folder.works(&[track, more].concat());
        let scale = Project::open(&folder.0.join(&project)).unwrap();
        let Some(Scale::Rectangle { corners, .. }) = scale.calibration.scale else {
            panic!("no rectangle")
        };
        (said.notes, corners[0])
    };
    let (notes, first) = said("100,300,400,360,400,310,100,260", "2x0.2");
    assert_eq!(first, Point::new(100.0, 300.0));
    assert!(
        notes.contains("2 m, is taken from 100,300 to 400,360"),
        "{notes}"
    );
    assert!(!notes.contains("guess"), "{notes}");
    // Begun at another corner, it is still as it was given.
    let (notes, first) = said("400,360,400,310,100,260,100,300", "0.2x2");
    assert_eq!(first, Point::new(400.0, 360.0));
    assert!(notes.contains("from 400,360 to 400,310"), "{notes}");
    let (notes, first) = said("100,260,400,310,400,360,100,300", "2.0x0.2");
    assert_eq!(first, Point::new(100.0, 300.0));
    assert!(notes.contains("this is a guess"), "{notes}");
}

#[test]
fn what_makes_no_sense_is_explained_before_tracking() {
    let folder = Folder::with_clip("camera-wrong");
    let start = ["track", CLIP, "--at", "80,400"];
    let fails = |code, more: &[&str]| folder.fails(code, &[&start[..], more].concat());
    let square = "100,300,200,300,200,200,100,200=1x1m";
    let said = fails(2, &["--rectangle", square, "--scale", "1,1,1,100=1m"]);
    assert!(said.contains("cannot be used with"), "{said}");
    let said = fails(2, &["--rectangle", "1,2,3,4=1x1m"]);
    assert!(said.contains("needs 8 numbers"), "{said}");
    let line = "100,300,200,300,300,300,100,200=1x1m";
    let said = fails(1, &["--rectangle", line]);
    assert!(said.contains("Check the numbers in --rectangle"), "{said}");
    let floor = "170,320,470,320,395,220,245,220=2x2m";
    let said = fails(1, &["--rectangle", floor, "--origin", "320,60"]);
    assert!(said.contains("Move the zero point"), "{said}");
    let said = fails(2, &["--straight-edge", "10,20,300,30,600,20"]);
    assert!(said.contains("at least 4 points"), "{said}");
    let middle = "100,240,300,240,400,240,500,240";
    let said = fails(1, &["--straight-edge", middle]);
    assert!(said.contains("too little about the lens"), "{said}");
}

#[test]
fn an_edge_that_is_straight_already_is_told() {
    let folder = Folder::with_clip("camera-straight");
    let edge = "20,30,170,30,320,30,470,30,620,30";
    let said = folder.works(&with(&["--straight-edge", edge]));
    assert!(
        said.notes.contains("there is nothing to correct"),
        "{}",
        said.notes
    );
}
