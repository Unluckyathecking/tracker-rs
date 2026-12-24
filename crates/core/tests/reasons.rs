//! The reason given for losing an object must be true.

use tracker_core::geom::Point;
use tracker_core::synth::{Pose, Scene};
use tracker_core::track::{Fix, Miss, Object, Tracker};

const RADIUS: f64 = 20.0;

/// A ball dropped in an upright phone film: middle and what the tracker said of each picture.
fn drop_from(y: f64, outline: f64, count: usize) -> Vec<(f64, Result<Fix, Miss>)> {
    let scene = Scene {
        width: 1080,
        height: 1920,
        radius: RADIUS,
        noise: 3.0,
        ..Scene::default()
    };
    let height = |k: usize| y + 0.5 * 3000.0 * (k as f64 / 30.0).powi(2);
    let picture = |k: usize| {
        let centre = Point::new(540.0, height(k));
        scene.render(Pose { centre, angle: 0.0 }, k as u64)
    };
    let first = picture(0);
    let object = Object::sized(&first, Point::new(540.0, y), outline);
    let mut tracker = Tracker::new(&first, object, 0.0).unwrap();
    (1..count)
        .map(|k| (height(k), tracker.step(picture(k), k as f64 / 30.0)))
        .collect()
}

#[test]
fn a_ball_well_inside_the_picture_is_not_called_at_its_edge() {
    let said = drop_from(150.0, 169.0, 12);
    let all_blame_the_outline = said.iter().all(|(_, found)| *found == Err(Miss::Outline));
    assert!(all_blame_the_outline, "{said:?}");
}

#[test]
fn a_ball_that_leaves_the_picture_is_called_at_its_edge() {
    let said = drop_from(1500.0, RADIUS, 20);
    let (y, why) = said.iter().find(|(_, found)| found.is_err()).unwrap();
    assert_eq!(*why, Err(Miss::Edge), "{said:?}");
    assert!(*y > 1920.0 - 2.0 * RADIUS, "{said:?}");
}

#[test]
fn an_outline_too_big_reaches_the_edge_before_the_ball_and_only_the_outline_is_blamed() {
    let said = drop_from(1800.0, 4.0 * RADIUS, 7);
    let at_edge = said.iter().find(|(_, found)| *found == Err(Miss::Edge));
    let (y, _) = at_edge.unwrap_or_else(|| panic!("{said:?}"));
    assert!(*y < 1920.0 - 2.0 * RADIUS, "{said:?}");
    assert_eq!(
        Miss::Edge.to_string(),
        "The outline has reached the edge of the picture."
    );
}

#[test]
fn a_ball_clicked_half_outside_the_picture_is_told_so_by_its_outline() {
    let said = drop_from(0.0, RADIUS, 8);
    let still_cut_off = said.iter().filter(|(y, _)| *y < RADIUS);
    let whys: Vec<_> = still_cut_off.map(|(_, found)| *found).collect();
    assert_eq!(whys, [Err(Miss::Outline); 3], "{said:?}");
    let never_at_edge = said.iter().all(|(_, found)| *found != Err(Miss::Edge));
    assert!(never_at_edge, "{said:?}");
}
