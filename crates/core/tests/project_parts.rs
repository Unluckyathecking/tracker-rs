//! What tools keep in a project: saved, read again, and refused if it is harmful.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tracker_core::project::{Clip, Project, ProjectError};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Lamps {
    name: String,
    at: Vec<f64>,
}

const KEY: &str = "lamps";

fn project() -> Project {
    Project::new(Clip {
        name: "a.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: 30.0,
    })
}

fn lamps(name: &str, at: &[f64]) -> Lamps {
    Lamps {
        name: name.into(),
        at: at.into(),
    }
}

/// A file with this in the place of what a tool kept.
fn opened(part: Value) -> Result<Project, ProjectError> {
    let mut file: Value = serde_json::from_slice(&project().to_bytes().unwrap()).unwrap();
    file["tools"] = json!({ KEY: part });
    Project::from_bytes(file.to_string().as_bytes())
}

#[test]
fn a_part_comes_back_as_it_was() {
    let mut project = project();
    assert_eq!(project.part(KEY), Ok(Lamps::default()));
    let part = lamps("Red", &[0.1 + 0.2, -1e-9]);
    project.set_part(KEY, &part).unwrap();
    let again = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
    assert_eq!(again, project);
    assert_eq!(again.part(KEY), Ok(part));
}

#[test]
fn a_part_with_nothing_in_it_leaves_no_trace() {
    let mut project = project();
    let before = project.clone();
    project.set_part(KEY, &lamps("Red", &[])).unwrap();
    project.set_part(KEY, &Lamps::default()).unwrap();
    assert_eq!(project, before);
    let text = String::from_utf8(project.to_bytes().unwrap()).unwrap();
    assert!(!text.contains("tools"), "{text}");
}

/// Otherwise all the other work in the project could not be saved either.
#[test]
fn what_could_not_be_saved_is_refused_at_once() {
    let mut project = project();
    let good = lamps("Red", &[1.0]);
    project.set_part(KEY, &good).unwrap();
    for bad in [
        lamps("Red", &[f64::NAN]),
        lamps("Red", &[f64::INFINITY]),
        lamps("Red", &[1e19]),
        lamps("a\nb", &[]),
        lamps(&"a".repeat(256), &[]),
    ] {
        assert!(project.set_part(KEY, &bad).is_err(), "{bad:?}");
        assert_eq!(project.part(KEY), Ok(good.clone()));
    }
}

#[test]
fn a_part_that_its_tool_cannot_read_is_kept() {
    let part = json!({"from a": ["later", "version", 7, null, true]});
    let project = opened(part.clone()).unwrap();
    assert!(project.part::<Lamps>(KEY).is_err());
    let again = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
    assert_eq!(again.tools[KEY], part);
}

#[test]
fn a_harmful_part_is_refused() {
    let deep = (0..40).fold(json!(1), |inside, _| json!([inside]));
    for bad in [
        json!(1e19),
        json!({"at": [-1e300]}),
        json!("a\u{202e}b"),
        json!({"a\u{1b}b": 1}),
        json!(vec![0; (1 << 20) + 1]),
        deep,
    ] {
        let why = opened(bad).unwrap_err();
        assert!(matches!(why, ProjectError::Damaged(_)), "{why}");
    }
}
