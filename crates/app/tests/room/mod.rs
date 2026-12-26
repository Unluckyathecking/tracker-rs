//! How much of a short window is left for the graph.

use super::*;
use tracker_app::model::Unit;
use tracker_core::calibration::Scale;
use tracker_core::project::{Clip, Project, TrackedObject};
use tracker_core::video::Video;

/// Someone who follows a ball that goes behind a post, in a project with this unit.
fn person_who_lost_it(folder: &Path, video: &Path, unit: Option<Unit>) -> Person<'static> {
    let mut project = Project::new(Clip::of(&Video::open(video).unwrap()));
    if let Some(unit) = unit {
        let (a, b) = demo::ROD;
        let length = match unit {
            Unit::Metres => 1.0,
            Unit::Centimetres => 100.0,
            Unit::Millimetres => 1000.0,
        };
        project.calibration.scale = Some(Scale::Line { a, b, length });
        project.calibration.unit = unit.symbol().into();
    }
    project.objects.push(TrackedObject::new("Ball"));
    let file = folder.join("throw.motion");
    project.save(&file).unwrap();
    let mut person = Person::at(LAPTOP_AT_200);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().go_to(Step::Object);
    person.look();
    person.click_the_circle_at(demo::pixel(0.0));
    person.wait("tracking to stop", |p| p.is_tracked());
    person.session().trouble().expect("the post hides it");
    person
}

/// Before the user goes on, the video and the reason for stopping need room. A curve comes
/// with its number, a warning and a button, and a line of the wrong shape has a longer number.
#[test]
fn a_curve_leaves_room_for_the_graph_while_tracking_is_stopped() {
    let folder = new_folder("room");
    let video = clips::hidden(&folder);
    for unit in [None].into_iter().chain(Unit::ALL.map(Some)) {
        let mut person = person_who_lost_it(&folder, &video, unit);
        for curve in ["Parabola", "Straight line"] {
            person.click(curve);
            // As a pixel on the screen of the laptop.
            let height = LAPTOP.x / LAPTOP_AT_200.x * person.graph_height();
            person::tell(&format!("GRAPH {height}, {curve} with {unit:?}, stopped"));
            assert!(height >= 150.0, "{height}, {curve} with {unit:?}");
            let is_right = curve == "Parabola";
            let is_known = !person.sees("uncertainty\u{a0}not\u{a0}known");
            assert_eq!(is_known, is_right, "{curve} with {unit:?}");
            assert!(person.sees("The object was lost, and it moved fast for its size"));
            // It is there to be clicked, and not cut off.
            person.find("More detail");
        }
        // With a place to judge, there are more buttons below the graph.
        person.click("Next place to check");
        person.wait("its picture", |p| p.window.state().is_up_to_date());
        person.find("This is right");
        let height = LAPTOP.x / LAPTOP_AT_200.x * person.graph_height();
        person::tell(&format!("GRAPH {height}, a place on show with {unit:?}"));
        assert!(height >= 150.0, "{height}, a place on show with {unit:?}");
    }
    once_free(|| std::fs::remove_dir_all(&folder));
}
