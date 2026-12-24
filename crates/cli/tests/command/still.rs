//! A click that took hold of what is behind the object.

use super::*;
use tracker_core::fit::Doubt;

/// Beside where the ball passes, and with a pattern of its own.
const WALL: &str = "250,200";

fn count(said: &str) -> usize {
    said.matches(&format!("Warning: {}", Doubt::HardlyMoved))
        .count()
}

/// A ball that falls past a wall with a pattern.
fn falling(folder: &Folder) {
    let pictures = (0..40).map(|k| {
        let t = k as f64 / 60.0;
        let centre = Point::new(180.0, 30.0 + 900.0 * t * t);
        Scene::default().render(Pose { centre, angle: 0.0 }, k)
    });
    let path = folder.0.join("a.mkv");
    encode(&path, 60.0, Codec::Lossless, None, pictures).unwrap();
}

#[test]
fn an_object_that_hardly_moved_is_told_once_with_or_without_a_curve() {
    let folder = Folder::new("still");
    falling(&folder);
    let track = |at: &str, more: &str| {
        let all = format!("track a.mkv --at {at} --radius 20 {more}");
        folder.works(&all.split(' ').collect::<Vec<_>>())
    };
    for (at, times) in [(WALL, 1), ("180,30", 0)] {
        for curve in ["", "--fit y=parabola "] {
            let name = format!("{times}{}", curve.len());
            let table = format!("{name}.csv");
            let said = track(at, &format!("{curve}--project {name} --csv {table}"));
            assert_eq!(count(&said.notes), times, "{curve}: {}", said.notes);
            let table = folder.read(&table);
            assert_eq!(count(&table), times, "{curve}: {table}");
            // The project remembers the curve.
            let said = folder.works(&["export", &name]);
            assert_eq!(count(&said.notes), times, "{curve}: {}", said.notes);
        }
    }
}
