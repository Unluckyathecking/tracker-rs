//! How high the graph is once tracking has stopped, with short and long units.

use super::*;
use egui_kittest::kittest::NodeT;
use tracker_core::calibration::Scale;
use tracker_core::project::{Clip, Project, TrackedObject};
use tracker_core::video::Video;

fn stopped(
    size: Vec2,
    folder: &Path,
    video: &Path,
    unit: Option<&str>,
    objects: usize,
) -> Person<'static> {
    let mut project = Project::new(Clip::of(&Video::open(video).unwrap()));
    if let Some(unit) = unit {
        let (a, b) = demo::ROD;
        project.calibration.scale = Some(Scale::Line { a, b, length: 1.0 });
        project.calibration.unit = unit.into();
    }
    for name in ["Ball", "Another ball"].into_iter().take(objects) {
        project.objects.push(TrackedObject::new(name));
    }
    let file = folder.join("room.motion");
    project.save(&file).unwrap();
    let mut person = Person::at(size);
    person.drop_file(&file);
    person.wait("the project to open", |p| p.shows_video());
    let desk = &mut person.window.state_mut().desk;
    desk.session_mut().unwrap().go_to(Step::Object);
    person.look();
    person.click_on_video(demo::pixel(0.0));
    person.wait("tracking to stop", |p| p.is_tracked());
    person
}

/// The words in and under the graph's panel, and where they are.
fn words(person: &Person<'_>) -> String {
    let all = person.window.query_all_by(|_| true);
    let told = all.filter_map(|node| {
        let access = node.accesskit_node();
        let text = access.label().or(access.value())?;
        let rect = node.rect();
        let is_row = rect.right() > 330.0 && rect.height() < 80.0;
        is_row.then(|| {
            format!(
                "    {:.0}-{:.0} x {:.0}-{:.0} {text:?}",
                rect.top(),
                rect.bottom(),
                rect.left(),
                rect.right()
            )
        })
    });
    told.collect::<Vec<_>>().join("\n")
}

/// As a pixel on the screen of the laptop. Before the user goes on, the video and the reason
/// for stopping need room.
#[test]
fn the_graph_stays_large_enough_with_a_long_unit() {
    let folder = new_folder("room");
    let clips = [
        ("hidden", clips::hidden(&folder)),
        ("at rest", clips::at_rest(&folder)),
    ];
    let (mut heights, mut small) = (Vec::new(), Vec::new());
    for (name, video) in &clips {
        for unit in [None, Some("m"), Some("centimetres")] {
            for objects in [1, 2] {
                let mut person = stopped(LAPTOP_AT_200, &folder, video, unit, objects);
                for button in [None, Some("Straight line"), Some("Parabola")] {
                    if let Some(button) = button {
                        person.click(button);
                    }
                    let height = LAPTOP.x / LAPTOP_AT_200.x * person.graph_height();
                    let state = format!("{name}, {unit:?}, {objects}, {button:?}: {height}");
                    if height < 150.0 {
                        small.push(format!("{state}\n{}", words(&person)));
                    }
                    heights.push(state);
                }
            }
        }
    }
    let (heights, small) = (heights.join("\n"), small.join("\n"));
    assert!(small.is_empty(), "{small}\nall heights\n{heights}");
}
