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
    let curve = "--fit y=parabola";
    for (at, times) in [(WALL, 1), ("180,30", 0)] {
        let name = format!("{times}");
        let said = track(at, &format!("--project {name} --csv {name}-a.csv"));
        assert_eq!(count(&said.notes), times, "{}", said.notes);
        let said = track(at, &format!("{curve} --csv {name}-b.csv"));
        assert_eq!(count(&said.notes), times, "{}", said.notes);
        for file in ["a", "b"] {
            let table = folder.read(&format!("{name}-{file}.csv"));
            assert_eq!(count(&table), times, "{file}: {table}");
        }
        for more in [None, Some("y=parabola")] {
            let mut args = vec!["export", name.as_str()];
            args.extend(more.into_iter().flat_map(|fit| ["--fit", fit]));
            let said = folder.works(&args);
            assert_eq!(count(&said.notes), times, "{more:?}: {}", said.notes);
        }
    }
}
