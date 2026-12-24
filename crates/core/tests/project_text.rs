//! Names and units in a project: what is kept, and what is refused.

use serde_json::{Value, json};
use tracker_core::image::Yuv;
use tracker_core::project::{Clip, Project, ProjectError, TrackedObject};
use tracker_core::video::{Codec, Video, encode};

/// Every place in a project that holds text.
const PLACES: [&str; 3] = ["/clip/name", "/calibration/unit", "/objects/0/name"];

fn project() -> Project {
    let clip = Clip {
        name: "throw.mp4".into(),
        width: 640,
        height: 480,
        frames: 60,
        rate: 30.0,
    };
    Project {
        objects: vec![TrackedObject::new("Ball")],
        ..Project::new(clip)
    }
}

fn written() -> Value {
    serde_json::from_slice(&project().to_bytes().unwrap()).unwrap()
}

/// Open a project with some text in one place, and what a project made in the
/// program with the same text says when it is saved.
fn with(place: &str, text: &str) -> [Result<(), String>; 2] {
    let mut value = written();
    *value.pointer_mut(place).unwrap() = json!(text);
    let opened = Project::from_bytes(value.to_string().as_bytes());
    let mut project = project();
    match place {
        "/clip/name" => project.clip.name = text.into(),
        "/calibration/unit" => project.calibration.unit = text.into(),
        _ => project.objects[0].name = text.into(),
    }
    let saved = project.to_bytes();
    if let (Ok(opened), Ok(_)) = (&opened, &saved) {
        assert_eq!(*opened, project);
    }
    [
        opened.map(drop).map_err(|why| {
            assert!(matches!(why, ProjectError::Damaged(_)), "{why}");
            why.to_string()
        }),
        saved.map(drop).map_err(|why| {
            assert!(matches!(why, ProjectError::Unsound(_)), "{why}");
            why.to_string()
        }),
    ]
}

#[test]
fn every_text_in_a_project_is_looked_at() {
    fn texts(value: &Value, at: &str, found: &mut Vec<String>) {
        match value {
            Value::String(_) => found.push(at.to_owned()),
            Value::Array(all) => {
                for (k, v) in all.iter().enumerate() {
                    texts(v, &format!("{at}/{k}"), found);
                }
            }
            Value::Object(all) => {
                for (k, v) in all {
                    texts(v, &format!("{at}/{k}"), found);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    texts(&written(), "", &mut found);
    found.sort();
    let mut places = PLACES;
    places.sort();
    assert_eq!(found, places);
}

#[test]
fn names_people_give_are_kept() {
    for name in [
        "",
        "Ball 1",
        "m",
        "µm",
        "Ω",
        "a,\"b\"\\c/d",
        "Träger Nº 2",
        // The same letter as two characters, as Macs write file names.
        "cafe\u{301}.mov",
        "كرة حمراء",
        "קליע ראשון",
        "小球",
        "ボール",
        "공",
        "गेंद",
        // Persian and Hindi use joiners inside words.
        "می\u{200c}خواهم",
        "क्\u{200d}ष",
        // Marks that keep a bracket on its own side of Hebrew or Arabic.
        "כדור (א)\u{200f}",
        "كرة (1)\u{61c}",
        "\u{200e}IMG 12.mp4",
        "⚽",
        "❤\u{fe0f}",
        "👩\u{200d}🔬",
        "🏳\u{fe0f}\u{200d}🌈",
        "👍🏽",
        "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
        // Macs put this before "pm" in the names of screen recordings.
        "Screen Recording 2026-12-24 at 3.15.02\u{202f}pm.mov",
        // Another way to draw a Chinese character.
        "葛\u{e0100}",
    ] {
        for place in PLACES {
            for result in with(place, name) {
                assert_eq!(result, Ok(()), "{name:?} at {place}");
            }
        }
    }
}

#[test]
fn characters_that_nobody_can_see_are_refused() {
    for hidden in [
        '\0',
        '\u{7}',
        '\u{8}',
        '\t',
        '\n',
        '\r',
        '\u{1b}',
        '\u{7f}',
        '\u{85}',
        '\u{9b}',
        // New lines and paragraphs.
        '\u{2028}',
        '\u{2029}',
        // Changes of direction that last.
        '\u{202a}',
        '\u{202b}',
        '\u{202c}',
        '\u{202d}',
        '\u{202e}',
        '\u{2066}',
        '\u{2067}',
        '\u{2068}',
        '\u{2069}',
        // Nothing at all.
        '\u{ad}',
        '\u{180e}',
        '\u{200b}',
        '\u{2060}',
        '\u{2064}',
        '\u{206a}',
        '\u{206f}',
        '\u{feff}',
        '\u{fff9}',
        '\u{fffb}',
        '\u{e0001}',
    ] {
        for place in PLACES {
            for text in [
                format!("m{hidden}s"),
                format!("{hidden}"),
                format!("m{hidden}"),
            ] {
                for result in with(place, &text) {
                    let why = result.expect_err(&format!("{text:?} at {place}"));
                    assert!(why.contains("cannot be seen"), "{why}");
                    assert!(!why.contains(hidden), "{why:?}");
                }
            }
        }
    }
}

#[test]
fn text_can_be_as_long_as_the_name_of_a_file() {
    for place in PLACES {
        // Letters count, and not the bytes they take.
        for letter in ["m", "球"] {
            assert_eq!(with(place, &letter.repeat(255)), [Ok(()), Ok(())]);
            for result in with(place, &letter.repeat(256)) {
                let why = result.unwrap_err();
                assert!(why.contains("too long") && why.len() < 200, "{why}");
            }
        }
    }
}

#[test]
fn a_damaged_file_cannot_write_its_own_message() {
    let long = "x".repeat(100_000);
    for text in ["\u{1b}[2JAll is well\u{202e}\n", long.as_str()] {
        let mut value = written();
        value["objects"][0]["fit"] = json!({"axis": text, "model": "Line", "between": null});
        let error = Project::from_bytes(value.to_string().as_bytes()).unwrap_err();
        let why = error.to_string();
        assert!(matches!(error, ProjectError::Damaged(_)));
        assert!(!why.contains(['\u{1b}', '\u{202e}', '\n']), "{why:?}");
        assert!(why.chars().count() < 400, "{}", why.len());
    }
}

#[test]
fn a_video_with_an_odd_name_does_not_stop_a_project_being_saved() {
    let folder = std::env::temp_dir().join(format!("odd-name-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    // Every system allows this one.
    let path = folder.join("clip\u{202e}4pm.mp4");
    let picture = Yuv::new(64, 48, vec![90; Yuv::byte_len(64, 48)]).unwrap();
    let pictures = std::iter::repeat_n(picture, 5);
    let written = encode(&path, 30.0, Codec::Mpeg4 { quality: 3 }, None, pictures);
    let video = written.and_then(|()| Video::open(&path));
    std::fs::remove_dir_all(&folder).unwrap();
    let project = Project::new(Clip::of(&video.unwrap()));
    assert_eq!(project.clip.name, "clip\u{fffd}4pm.mp4");
    let bytes = project.to_bytes().unwrap();
    assert_eq!(Project::from_bytes(&bytes).unwrap(), project);
}
