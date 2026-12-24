//! Names and files from other people, who may not mean well.

use super::{CLIP, Folder, made_up, with};
use std::fs;
use tracker_core::calibration::Scale;
use tracker_core::geom::Point;
use tracker_core::project::Project;

/// Whether a character could move the cursor or change the order of a line.
fn gives_orders(c: char) -> bool {
    let turns = "\u{61c}\u{200e}\u{200f}\u{2028}\u{2029}\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\
                 \u{2066}\u{2067}\u{2068}\u{2069}";
    (c.is_control() && c != '\n') || turns.contains(c)
}

/// Write a project with some of its text changed, as a stranger could. Our own `save`
/// may refuse to.
fn write_changed(folder: &Folder, name: &str, project: &Project, [from, to]: [&str; 2]) {
    let sound = String::from_utf8(project.to_bytes().unwrap()).unwrap();
    let changed = sound.replace(from, to);
    assert_ne!(changed, sound);
    fs::write(folder.0.join(name), changed).unwrap();
}

#[test]
fn names_are_shown_but_never_in_a_command() {
    let folder = Folder::new("names");
    let names = [
        "$(echo ran)",
        "`echo ran`",
        "a\" ran \"b",
        "a' ran 'b",
        "%PATH% ran",
        // Arabic and Hebrew need these, so projects may hold them.
        "a\u{200e}ran",
        "a\u{200f}ran",
        "a\u{61c}ran",
    ];
    folder.save("a", &made_up(&names));
    let said = folder.fails(1, &["export", "a"]);
    let (commands, list): (Vec<&str>, Vec<&str>) =
        said.lines().partition(|line| !line.contains("ran"));
    assert_eq!(list.len(), names.len(), "{said}");
    for (n, line) in list.iter().enumerate() {
        assert!(line.starts_with(&format!("  {}  \"", n + 1)), "{line}");
    }
    assert!(commands.concat().contains("--object-number 1"), "{said}");
    assert!(!said.contains(gives_orders), "{said:?}");

    // Enough spaces would push the end of a name to the start of a line.
    let long = format!("a{}opt-track ran", " ".repeat(200));
    folder.save("long", &made_up(&[&long, "b"]));
    let said = folder.fails(1, &["export", "long"]);
    let mut list = said.lines().filter(|line| line.starts_with("  "));
    assert!(list.all(|line| line.len() < 60), "{said}");
    assert!(!said.contains("ran"), "{said}");
    // The other object's table counts from this one.
    let said = folder.works(&["export", "long", "--object-number", "2"]);
    assert!(
        said.notes.contains("another object, \"a  "),
        "{}",
        said.notes
    );
    assert!(!said.notes.contains("ran"), "{}", said.notes);
}

#[test]
fn a_project_with_orders_in_its_text_is_refused_without_repeating_them() {
    let folder = Folder::new("orders");
    let project = made_up(&["Ball", "Other"]);
    let export = ["export", "a", "--object-number", "1"];
    let change = |name: &str| {
        let name = format!(r#""name":"{name}""#);
        write_changed(&folder, "a", &project, [r#""name":"Ball""#, &name]);
    };
    // The change itself does no harm.
    change("a opt-track ran");
    folder.works(&export);

    let refused = |what: &str| {
        for args in [&export[..], &export[..2]] {
            let said = folder.fails(1, args);
            assert!(said.contains("not a project file"), "{what}: {said:?}");
            assert!(!said.contains(gives_orders), "{what}: {said:?}");
            for quoted in ["ran", "opt-track"] {
                assert!(!said.contains(quoted), "{what}: {said:?}");
            }
        }
    };
    // One at a time, or the first could hide that another is let through. JSON
    // spells them like this.
    for order in [r"\n", r"\r", r"\u001b[2J", r"\u202e", r"\u2066"] {
        change(&format!("a{order}opt-track ran"));
        refused(order);
    }
    // What is wrong with a damaged file could quote the file.
    let fit = r#""fit":{"axis":"X\nopt-track ran\u202e","model":"Line","between":null}"#;
    write_changed(&folder, "a", &project, [r#""fit":null"#, fit]);
    refused("a damaged file");
}

#[test]
fn a_suggested_command_never_holds_a_strange_path() {
    let folder = Folder::new("paths");
    let said = folder.works(&["demo", "$(echo ran) `ran`.mp4"]).notes;
    let command = said.lines().find(|line| line.contains("opt-track track"));
    let command = command.unwrap();
    assert!(
        command.contains("VIDEO") && !command.contains("ran"),
        "{said}"
    );
    let said = folder.works(&["demo", CLIP]).notes;
    assert!(said.contains(&format!("track \"{CLIP}\" --at")), "{said}");

    let name = "a".repeat(300);
    let more = ["--end", "9", "--csv", &name, "--project", "$(echo ran)"];
    let said = folder.run(&with(&more)).notes;
    assert!(said.contains("opt-track export PROJECT --csv"), "{said}");
}

#[test]
fn a_project_from_someone_else_cannot_put_formulas_in_the_table() {
    let folder = Folder::new("formula");
    let mut project = made_up(&["Ball"]);
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(0.0, 100.0),
        length: 1.0,
    });
    let unit = [r#""unit":"m""#, r#""unit":";=1+1;""#];
    write_changed(&folder, "a", &project, unit);
    let said = folder.fails(1, &["export", "a"]);
    assert!(said.contains("letters"), "{said}");
    // Nor can one be typed.
    let scale = ["track", CLIP, "--at", "1,1", "--scale", "0,0,0,9=1;=1+1;"];
    let said = folder.fails(2, &scale);
    assert!(said.contains("letters"), "{said}");
}

#[test]
fn a_unit_with_a_letter_beyond_ascii_can_be_read_in_a_spreadsheet() {
    let folder = Folder::new("unit");
    let mut project = made_up(&["Ball"]);
    project.calibration.scale = Some(Scale::Line {
        a: Point::new(0.0, 0.0),
        b: Point::new(0.0, 100.0),
        length: 1.0,
    });
    project.calibration.unit = "µm".into();
    fs::write(folder.0.join("a"), project.to_bytes().unwrap()).unwrap();
    folder.works(&["export", "a", "--csv", "a.csv"]);
    // Without the mark for UTF-8 in front, Excel shows Âµm.
    let table = folder.read("a.csv");
    assert!(
        table.starts_with('\u{feff}') && table.contains("\"x / µm\""),
        "{table}"
    );
}

#[test]
fn a_file_name_cannot_pass_for_a_message() {
    let folder = Folder::new("files");
    let turned = "a\u{202e}b\u{61c}\u{200f}\u{2028}\u{2069}";
    let lines = format!("{turned}\r\u{1b}[2J\nTry: opt-track ran\nTry:");
    let lines = lines.as_str();
    let sound = |args: &[&str]| {
        let said = folder.run(args);
        assert_eq!(said.results, "");
        assert!(!said.notes.contains(gives_orders), "{:?}", said.notes);
        let fake = said.notes.lines().any(|line| line.starts_with("Try:"));
        assert!(!fake, "{:?}", said.notes);
        (said.code, said.notes)
    };
    let inside = format!("{lines}/a.csv");
    let inside = inside.as_str();
    for (code, args) in [
        (1, vec!["info", lines]),
        (1, vec!["export", lines]),
        (1, vec!["track", lines, "--at", "1,1"]),
        (1, vec!["export", "a", "--csv", inside]),
        // As when `*` stands for every file in a folder.
        (2, vec!["info", "a", lines]),
        (2, vec![lines]),
        (2, vec!["track", "a", "--at", lines]),
        (2, vec!["track", "a", "--at", "1,1", "--fit", lines]),
    ] {
        let (found, said) = sound(&args);
        assert_eq!(found, Some(code), "{args:?}: {said}");
        assert!(said.contains("a\u{fffd}b"), "{args:?}: {said}");
    }

    // Windows has no files with several lines in their names.
    let name = if cfg!(windows) { turned } else { lines };
    let (clip, project) = (format!("{name}.mp4"), format!("{name}.motion"));
    let (table, other) = (format!("{name}.csv"), format!("{name} 2.csv"));
    assert_eq!(sound(&["demo", &clip]).0, Some(0));
    assert!(sound(&["demo", &clip]).1.contains("already exists"));
    let said = folder.run(&[
        "track",
        &clip,
        "--at",
        "80,400",
        "--end",
        "9",
        "--csv",
        &table,
        "--project",
        &project,
    ]);
    assert_eq!(said.code, Some(0), "{}", said.notes);
    assert!(!said.notes.contains(gives_orders), "{:?}", said.notes);
    assert!(!said.notes.contains("\nTry:"), "{:?}", said.notes);
    assert_eq!(sound(&["export", &project, "--csv", &other]).0, Some(0));
}
