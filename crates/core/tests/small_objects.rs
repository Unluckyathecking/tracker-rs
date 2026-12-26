//! A small object is easily followed to the wrong place, and its ± does not show it.

use tracker_core::geom::Point;
use tracker_core::project::{Clip, Mark, Project, TrackedObject};

/// Whether it is said, for marks of these sizes in pixels.
fn is_told(radii: &[f64], run: Option<u32>) -> bool {
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 1920,
        height: 1080,
        frames: radii.len(),
        rate: 30.0,
    });
    project.objects.push(TrackedObject::new("Ball"));
    for (frame, radius) in radii.iter().enumerate() {
        let place = Point::new(500.0, 100.0 + 20.0 * frame as f64);
        let mark = Mark {
            run,
            ..Mark::by_hand(frame as f64 / 30.0, place, *radius)
        };
        project.put(0, frame, mark);
    }
    let analysis = project.analyse(&project.objects[0]).unwrap();
    analysis.notes.iter().any(|note| {
        note == "This object is small in the picture, so it may have been followed to the wrong \
                 place. Check every place before you trust its ±."
    })
}

#[test]
fn a_small_object_that_was_followed_gets_a_warning() {
    assert!(is_told(&[13.9; 8], Some(0)));
    assert!(!is_told(&[14.0; 8], Some(0)));
    // It can look smaller further on.
    assert!(is_told(&[14.5, 14.2, 13.8, 13.5], Some(0)));
    // Nobody followed one that was marked by hand.
    assert!(!is_told(&[8.0; 8], None));
}
