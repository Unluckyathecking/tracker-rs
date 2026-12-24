//! Models kept as tracks, which never count as measurements.

use crate::made::{model, project, pushed, texts, times, typed};
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::motion::{Axes, Motion, MotionError, MotionModel, force_unit};
use tracker_core::project::{Mark, Project, TrackedObject};

fn throw() -> MotionModel {
    let start = typed(["-1", "0"], ["2", "4"]);
    pushed(["0", "-m*g"], start, &[("g", 9.81)], 60)
}

fn kept(project: &Project, model: &MotionModel) -> tracker_core::motion::ModelTrack {
    let found = project.predict(model, &times(61)).unwrap();
    found.paths[0].keep(model).unwrap()
}

/// With an object first seen in frame 30, which is where the zero is.
fn measured() -> Project {
    let mut project = project();
    project.calibration.origin = None;
    project.objects.push(TrackedObject::new("Ball"));
    for frame in 30..50 {
        let place = Point::new(100.0 + 3.0 * frame as f64, 200.0);
        let mark = Mark::by_hand(frame as f64 / 60.0, place, 9.0);
        project.put(0, frame, mark);
    }
    project
}

#[test]
fn a_kept_model_changes_no_measurement() {
    let before = measured();
    let mut after = before.clone();
    after.motions.models.push(throw());
    after.motions.tracks.push(kept(&before, &throw()));
    assert!(after.motions.tracks[0].places.contains_key(&0));
    assert_eq!(after.zero(), before.zero());
    let analyse = |project: &Project| project.analyse(&project.objects[0]).unwrap();
    assert_eq!(analyse(&after), analyse(&before));
    assert_eq!(after.objects, before.objects);
}

#[test]
fn a_kept_model_moves_as_the_model_did() {
    let project = project();
    let model = throw();
    let track = kept(&project, &model);
    assert_eq!(
        (track.label().as_str(), &track.model),
        ("Ball (model)", &model)
    );
    let live = project.predict(&model, &times(61)).unwrap();
    let motion = track.motion(&project).unwrap();
    assert_eq!(motion.len(), 61);
    for (a, b) in motion.iter().zip(&live.paths[0].moments) {
        assert_eq!(
            (a.frame, a.video_time, a.time),
            (b.frame, b.video_time, b.time)
        );
        assert!(a.position.distance(b.position) < 1e-9);
        // Found from the places, which is exact for a throw.
        assert!(a.velocity.unwrap().distance(b.velocity.unwrap()) < 1e-6);
        assert!(a.acceleration.unwrap().distance(b.acceleration.unwrap()) < 1e-4);
    }
}

/// As the marks of an object do.
#[test]
fn a_kept_model_stays_where_it_is_in_the_picture() {
    let mut project = project();
    let track = kept(&project, &throw());
    let before = track.motion(&project).unwrap();
    if let Some(Scale::Line { length, .. }) = &mut project.calibration.scale {
        *length *= 2.0;
    }
    let after = track.motion(&project).unwrap();
    for (a, b) in after.iter().zip(&before) {
        assert_eq!(a.pixel, b.pixel);
        assert!(a.position.distance(b.position * 2.0) < 1e-9);
    }
}

#[test]
fn nothing_in_sight_is_no_track() {
    let formulas = texts(["1000", "0"]);
    let far = model(
        Motion::Position {
            axes: Axes::Xy,
            formulas,
        },
        &[],
        60,
    );
    let found = project().predict(&far, &times(61)).unwrap();
    assert!(found.paths[0].moments.iter().all(|m| m.pixel.is_none()));
    assert_eq!(found.paths[0].keep(&far), Err(MotionError::OutOfSight));
}

#[test]
fn a_saved_project_holds_its_models() {
    let mut project = measured();
    let mut half_typed = throw();
    half_typed.numbers.clear();
    if let Motion::Forces(forces) = &mut half_typed.motion {
        forces.bodies[0].formulas[1] = "-m*(".into();
    }
    let track = kept(&project, &throw());
    project.motions.models = vec![throw(), half_typed];
    project.motions.tracks = vec![track];
    let again = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
    assert_eq!(again, project);
}

#[test]
fn forces_are_in_newtons_only_for_metres() {
    assert_eq!(force_unit("m"), "N");
    assert_eq!(force_unit("cm"), "kg cm/s^2");
}
