//! A curve fitted to a stretch of the motion.

use super::*;
use tracker_core::project::ClipRange;

#[test]
fn a_stretch_that_holds_no_point_in_use_is_told() {
    let folder = Folder::new("stretch");
    let mut project = made_up(&["Ball"]);
    // Only the first of its five points.
    project.objects[0].fit = Some(FitChoice {
        axis: Axis::X,
        model: Model::Line,
        between: Some((0.0, 0.01)),
    });
    project.range = Some(ClipRange {
        start: 1,
        end: 99,
        step: 1.try_into().unwrap(),
    });
    folder.save("a", &project);
    let said = folder.works(&["export", "a", "--csv", "a.csv"]);
    assert!(said.results.contains("  v = "), "{}", said.results);
    let told = "The stretch chosen for the curve has no points in use";
    assert!(said.notes.contains(told), "{}", said.notes);
}
