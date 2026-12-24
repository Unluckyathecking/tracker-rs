//! A circle round part of a block, which can slide along it.

#[path = "../../../core/tests/ramp/mod.rs"]
mod ramp;

use super::*;
use ramp::{LARGE, scene};

const WORDS: &str =
    "the circle may have slid along the object. Check that it stays on the same part.";

/// What is said, if anything.
fn told(said: &str) -> Vec<&str> {
    said.lines().filter(|line| line.contains(WORDS)).collect()
}

#[test]
fn a_circle_that_may_have_slid_is_told_when_followed_and_when_exported() {
    let mut times = 0;
    for seed in 0..4 {
        let folder = Folder::new(&format!("slid {seed}"));
        let scene = scene(seed, LARGE, false, false);
        let film = folder.0.join("a.mkv");
        encode(&film, 30.0, Codec::Lossless, None, scene.pictures(seed)).unwrap();
        let at = scene.at(0.0);
        let track = format!(
            "track a.mkv --at {},{} --radius {} --project a.motion --csv a.csv",
            at.x, at.y, scene.radius
        );
        let said = folder.works(&track.split(' ').collect::<Vec<_>>());
        let project = Project::open(&folder.0.join("a.motion")).unwrap();
        let from = project.objects[0].slid.values().next();
        let expected: Vec<String> = from
            .map(|from| format!("Warning: From frame {from} {WORDS}"))
            .into_iter()
            .collect();
        assert_eq!(told(&said.notes), expected, "{seed}");
        assert_eq!(told(&folder.read("a.csv")).len(), expected.len(), "{seed}");
        let said = folder.works(&["export", "a.motion"]);
        assert_eq!(told(&said.notes), expected, "{seed}");
        times += expected.len();
    }
    assert!(times > 0);
}
