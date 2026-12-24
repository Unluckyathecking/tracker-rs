//! Files to open in the real window. For measuring only.

#[path = "../../core/tests/fall/mod.rs"]
#[allow(dead_code)]
mod fall;

use std::path::PathBuf;
use tracker_core::demo;
use tracker_core::project::Clip;
use tracker_core::video::Video;

#[test]
fn write_the_files() {
    let Some(folder) = std::env::var_os("LAB_FILES").map(PathBuf::from) else {
        return;
    };
    let video = folder.join("throw.mp4");
    demo::write(&video).unwrap();
    let mut project = fall::fall();
    project.clip = Clip::of(&Video::open(&video).unwrap());
    project.save(&folder.join("graph.motion")).unwrap();
    project.objects.clear();
    project.save(&folder.join("click.motion")).unwrap();
    project.calibration.scale = None;
    project.calibration.unit = String::new();
    project.save(&folder.join("length.motion")).unwrap();
}
