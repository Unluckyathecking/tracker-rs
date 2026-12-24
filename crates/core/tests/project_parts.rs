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

/// A number that is not finite is written as `null`, which reads as no number.
#[test]
fn what_would_come_back_as_something_else_is_refused() {
    #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Lamp {
        on: bool,
        angle: Option<f64>,
        #[serde(skip)]
        lit: bool,
    }
    let good = Lamp {
        on: true,
        angle: Some(0.5),
        lit: false,
    };
    let mut project = project();
    project.set_part(KEY, &good).unwrap();
    for bad in [
        Lamp {
            angle: Some(f64::NAN),
            ..good.clone()
        },
        Lamp {
            angle: Some(f64::INFINITY),
            ..good.clone()
        },
        Lamp {
            lit: true,
            ..good.clone()
        },
    ] {
        let why = project.set_part(KEY, &bad).unwrap_err();
        assert!(why.ends_with("nothing has changed."), "{why}");
        assert_eq!(project.part(KEY), Ok(good.clone()));
    }
}

#[test]
fn a_part_that_its_tool_cannot_read_is_kept() {
    let part = json!({"from a": ["later", "version", 7, null, true]});
    let project = opened(part.clone()).unwrap();
    let why = project.part::<Lamps>(KEY).unwrap_err();
    assert!(why.contains("a newer version of the program"), "{why}");
    let again = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
    assert_eq!(*again.tools[KEY], part);
}

/// Whether or not the tool says that it does not know all of it.
#[test]
fn a_tool_cannot_delete_what_a_later_version_saved() {
    #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
    struct Room {
        width: f64,
        lamps: Vec<Lamp>,
        #[serde(default)]
        added_since: u32,
    }
    #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
    enum Lamp {
        Hanging { length: f64 },
        Fixed(Lamps),
    }
    let known = json!({"width": 2.0, "lamps": [
        {"Hanging": {"length": 1.0}}, {"Fixed": {"name": "Red", "at": [1.0]}},
    ]});
    let with = |at: &str, name: &str| {
        let mut part = known.clone();
        part.pointer_mut(at).unwrap()[name] = json!(null);
        part
    };
    for part in [
        with("", "colour"),
        with("/lamps/0/Hanging", "colour"),
        with("/lamps/1/Fixed", "colour"),
    ] {
        let mut project = opened(part.clone()).unwrap();
        let room: Room = project.part(KEY).unwrap();
        let wider = Room { width: 3.0, ..room };
        for change in [wider, Room::default()] {
            let why = project.set_part(KEY, &change).unwrap_err();
            assert!(why.contains("update the program"), "{why}");
            assert_eq!(*project.tools[KEY], part);
        }
    }
    // One from before a field was added can still be changed.
    let mut project = opened(known).unwrap();
    let room: Room = project.part(KEY).unwrap();
    let wider = Room { width: 3.0, ..room };
    project.set_part(KEY, &wider).unwrap();
    assert_eq!(project.part(KEY), Ok(wider));
}

/// Its own next change would delete it.
#[test]
fn a_part_that_its_tool_cannot_read_is_not_replaced() {
    let part = json!(["something", "else"]);
    let mut project = opened(part.clone()).unwrap();
    for change in [lamps("Red", &[]), Lamps::default()] {
        assert!(project.set_part(KEY, &change).is_err());
        assert_eq!(*project.tools[KEY], part);
    }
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

/// A project file with this in `tools`. What comes after that is wrong as well, so
/// only a reader that stops within `tools` can say that there is too much in it.
fn unread_after(tools: &str) -> String {
    let text = String::from_utf8(project().to_bytes().unwrap()).unwrap();
    let rest = text.strip_prefix('{').unwrap();
    let bytes = format!("{{\"tools\":{{{tools}}},\"clip\":7,{rest}");
    Project::from_bytes(bytes.as_bytes())
        .unwrap_err()
        .to_string()
}

fn zeros(count: usize) -> String {
    vec!["0"; count].join(",")
}

/// Each `0,` in a file takes sixteen times its size once it is read.
#[test]
fn a_file_with_too_much_in_it_is_refused_while_it_is_read() {
    let too_much = "This is not a project file, or it is damaged. \
                    The tools keep too much in this project.";
    let many = |count: usize, part: &str| -> String {
        let parts: Vec<String> = (0..count).map(|k| format!("\"t{k}\":{part}")).collect();
        parts.join(",")
    };
    let small = vec!["{\"a\":0}"; 1 << 17].join(",");
    let deep = format!("{}{}", "[".repeat(40), "]".repeat(40));
    for (what, tools) in [
        ("one tool", many(1, &format!("[{}]", zeros(1 << 21)))),
        ("many tools", many(100, &format!("[{}]", zeros(1 << 15)))),
        ("small groups", many(1, &format!("[{small}]"))),
        ("a tool for each piece", many(10_000, "0")),
        ("lists within lists", many(1, &deep)),
    ] {
        assert_eq!(unread_after(&tools), too_much, "{what}");
    }
    // What fits is read to the end, where the other mistake is.
    let why = unread_after(&many(100, &format!("[{}]", zeros(1000))));
    assert!(why.contains("clip") || why.contains("Clip"), "{why}");
}

/// Or a project that opened, and took more from each tool, could not be saved.
#[test]
fn the_tools_share_one_room() {
    let mut project = project();
    let large = lamps("", &vec![1.0; 600_000]);
    project.set_part("a", &large).unwrap();
    let why = project.set_part("b", &large).unwrap_err();
    assert_eq!(why, "The tools keep too much in this project.");
    assert!(project.part::<Lamps>("b") == Ok(Lamps::default()));
    let again = Project::from_bytes(&project.to_bytes().unwrap()).unwrap();
    assert!(again == project);
}
