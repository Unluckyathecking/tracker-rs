//! Opening the project files of Tracker.

use super::{CLIP, Folder};
use std::fs;
use std::io::{Cursor, Write};
use tracker_core::project::Project;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// Made for a clip of 60 frames, as the sample clip is, at half its rate.
const TRK: &str = include_str!("../../../core/tests/trk/throw.trk");

fn trk() -> String {
    TRK.replace("33.333333333333336", "16.666666666666668")
}

/// Write `old.trz`, with the sample clip in it as `throw.mp4`.
fn zip(folder: &Folder, text: &str) {
    let clip = fs::read(folder.0.join(CLIP)).unwrap();
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in [("old.trk", text.as_bytes()), ("videos/throw.mp4", &clip)] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    fs::write(folder.0.join("old.trz"), bytes).unwrap();
}

const IMPORT: [&str; 4] = ["import", "old.trz", "--project", "new.motion"];

#[test]
fn a_zipped_project_comes_with_its_video_and_says_what_is_missing() {
    let folder = Folder::with_clip("trz");
    zip(&folder, &trk());
    let said = folder.works(&IMPORT);
    let (brought, left_out) = said.results.split_once("Not brought across:\n").unwrap();
    assert!(brought.starts_with("Brought across:\n"), "{brought}");
    assert!(
        brought.contains("  \"Ball\": 2 points, mass 0.25 kg"),
        "{brought}"
    );
    for lost in ["The mass of \"Cart\"", "The colours"] {
        assert!(left_out.contains(lost), "{left_out}");
    }
    assert!(
        said.notes
            .contains("Note: The file does not say how its points were made.")
    );
    let clip = fs::read(folder.0.join(CLIP)).unwrap();
    assert_eq!(fs::read(folder.0.join("throw.mp4")).unwrap(), clip);

    let path = folder.0.join("new.motion");
    let project = Project::open(&path).unwrap();
    assert!(project.video_beside(&path).is_some());
    let said = folder.works(&["export", "new.motion", "--object-number", "1"]);
    assert_eq!(said.results.lines().count(), 3, "{}", said.results);
}

#[test]
fn a_file_saved_by_tracker_opens_with_its_video() {
    let folder = Folder::new("saved trz");
    let saved = include_bytes!("../../../core/tests/trk/saved.trz");
    fs::write(folder.0.join("old.trz"), saved).unwrap();
    let said = folder.works(&IMPORT);
    assert!(said.results.contains("\"mass A\": 19 points"));
    assert!(folder.0.join("throw.gif").exists());
    let said = folder.works(&["export", "new.motion"]);
    assert_eq!(said.results.lines().count(), 20, "{}", said.results);
}

#[test]
fn a_project_of_separate_pictures_says_what_to_do() {
    let folder = Folder::new("pictures trk");
    let text = trk().replace("videos/throw.mp4", "videos/ball01.PNG");
    fs::write(folder.0.join("old.trz"), text).unwrap();
    let said = folder.fails(1, &IMPORT);
    assert!(
        said.contains("\"ball01.PNG\"") && said.contains("Make one video"),
        "{said}"
    );
}

#[test]
fn nothing_there_is_overwritten_or_left_half_done() {
    let folder = Folder::with_clip("trz twice");
    zip(&folder, &trk());
    fs::write(folder.0.join("throw.mp4"), "mine").unwrap();
    let said = folder.fails(1, &IMPORT);
    assert!(said.contains("throw.mp4 already exists"), "{said}");
    assert_eq!(folder.read("throw.mp4"), "mine");
    assert!(!folder.0.join("new.motion").exists());
    fs::remove_file(folder.0.join("throw.mp4")).unwrap();

    // A project for another video.
    zip(&folder, &trk().replace(">60<", ">61<"));
    let said = folder.fails(1, &IMPORT);
    assert!(said.contains("does not match"), "{said}");
    assert!(!folder.0.join("throw.mp4").exists());
    assert!(!folder.0.join("new.motion").exists());
}

#[test]
fn a_project_without_its_video_asks_for_it_and_follows_no_path() {
    let folder = Folder::with_clip("trk");
    // It is really there, but only the user may say so.
    let clip = folder.0.join(CLIP).display().to_string();
    for path in [clip.as_str(), "http://example.com/a/throw.mp4"] {
        let text = trk().replace("videos/throw.mp4", path);
        fs::write(folder.0.join("old.trk"), text).unwrap();
        let said = folder.fails(1, &["import", "old.trk", "--project", "new.motion"]);
        assert!(said.contains("--video"), "{said}");
        assert!(
            !said.contains("example.com") && !said.contains("opt-track trk"),
            "{said}"
        );
    }
    let given = [
        "import",
        "old.trk",
        "--project",
        "new.motion",
        "--video",
        CLIP,
    ];
    let said = folder.works(&given);
    assert!(
        said.results
            .contains("The scale: a calibration stick 2 m long")
    );
    let said = folder.fails(1, &given);
    assert!(said.contains("already exists"), "{said}");
}

#[test]
fn other_files_are_refused_in_plain_words() {
    let folder = Folder::new("not trk");
    for (bytes, words) in [
        (&b"\x1b[2J<object/>"[..], "damaged"),
        (b"<object/>", "not a project from Tracker"),
        (b"<!DOCTYPE a><object/>", "document type"),
        (b"PK\x03\x04 and no more", "damaged"),
    ] {
        fs::write(folder.0.join("old"), bytes).unwrap();
        let said = folder.fails(1, &["import", "old", "--project", "new.motion"]);
        assert!(said.contains(words), "{said}");
        assert!(!said.contains('\u{1b}'), "{said:?}");
    }
    let said = folder.fails(1, &["import", "gone.trk", "--project", "new.motion"]);
    assert!(said.contains("There is no file at gone.trk"), "{said}");
}
