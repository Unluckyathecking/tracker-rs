//! The program as a user runs it.

use std::path::Path;
use std::process::Command;

fn run(folder: &Path, args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_tracker"))
        .current_dir(folder)
        .args(args)
        .output()
        .unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.success(), String::from_utf8(text).unwrap())
}

#[test]
fn from_sample_clip_to_g_and_a_table() {
    let folder = std::env::temp_dir().join(format!("tracker-command-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let said = |args: &[&str]| {
        let (worked, text) = run(&folder, args);
        assert!(worked, "{text}");
        text
    };
    assert!(said(&["demo", "a.mp4"]).contains("--scale"));
    assert!(said(&["info", "a.mp4"]).contains("640 x 480 pixels, 60 frames"));
    let line = "track a.mp4 --at 80,400 --scale 33,410,33,150=1m --fit y=parabola --csv a.csv --project a.json";
    let text = said(&line.split(' ').collect::<Vec<_>>());
    assert!(text.contains("60 positions."), "{text}");
    assert!(text.contains("  a = -9.8"), "{text}");
    let table = std::fs::read_to_string(folder.join("a.csv")).unwrap();
    assert_eq!(table.lines().count(), 61);
    // The same numbers come back from the saved project.
    assert_eq!(said(&["export", "a.json"]), table);

    let (worked, text) = run(&folder, &["track", "a.mp4", "--at", "9000,1"]);
    assert!(!worked && text.contains("outside the picture"), "{text}");
    let (worked, text) = run(&folder, &["demo", "a.mp4"]);
    assert!(!worked && text.contains("already exists"), "{text}");
    std::fs::remove_dir_all(&folder).unwrap();
}
