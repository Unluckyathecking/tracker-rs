//! The table as each kind of file.

use super::{Folder, made_up, with};
use calamine::{Data, Reader, Xlsx};
use std::fs;
use std::io::Cursor;
use tracker_core::export::FORMATS;

fn sheet(folder: &Folder, file: &str, name: &str) -> Vec<Vec<Data>> {
    let bytes = fs::read(folder.0.join(file)).unwrap();
    let mut book: Xlsx<_> = calamine::open_workbook_from_rs(Cursor::new(bytes)).unwrap();
    let sheet = book.worksheet_range(name).unwrap();
    sheet.rows().map(<[Data]>::to_vec).collect()
}

/// What is beside a word on the page about the file.
fn about(folder: &Folder, file: &str, word: &str) -> Vec<String> {
    let lines = sheet(folder, file, "About").into_iter();
    let lines = lines.filter(|line| line[0] == *word);
    lines.map(|line| line[1].to_string()).collect()
}

#[test]
fn every_format_in_the_list_can_be_asked_for() {
    let folder = Folder::new("formats");
    folder.save("a", &made_up(&["Ball"]));
    for command in ["export", "track"] {
        let help = folder.works(&[command, "--help"]).results;
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        for format in FORMATS {
            let told = format!(".{} ({})", format.ending, format.name);
            assert!(help.contains(&told), "{told} in {help}");
        }
    }
    for format in FORMATS {
        let endings = [format.ending.to_owned(), format.ending.to_uppercase()];
        // Names that differ in more than capitals, which are one file on a Mac and on Windows.
        for (name, ending) in ["small", "capitals"].into_iter().zip(endings) {
            let name = format!("{name}.{ending}");
            let said = folder.works(&["export", "a", "--table", &name]);
            assert!(said.notes.contains(&format!("Wrote {name}")));
            assert!(folder.0.join(name).metadata().unwrap().len() > 0);
        }
    }
}

#[test]
fn the_old_option_and_the_new_one_give_the_same_table() {
    let folder = Folder::new("old and new");
    folder.save("a", &made_up(&["Ball"]));
    folder.works(&["export", "a", "--csv", "old.xlsx"]);
    folder.works(&["export", "a", "--table", "new.csv"]);
    assert_eq!(folder.read("old.xlsx"), folder.read("new.csv"));
}

#[test]
fn a_tracked_throw_becomes_a_workbook() {
    let folder = Folder::with_clip("workbook");
    let files = ["--table", "a.xlsx", "--project", "a.motion"];
    let said = folder.works(&with(&[&["--fit", "y=parabola"], &files[..]].concat()));
    assert!(said.notes.contains("Wrote a.xlsx"), "{}", said.notes);
    folder.works(&["export", "a.motion", "--csv", "a.csv"]);
    let text = folder.read("a.csv");
    let text: Vec<&str> = text.trim_start_matches('\u{feff}').lines().collect();
    let data = sheet(&folder, "a.xlsx", "Data");
    assert_eq!(data.len(), text.len());
    for (cells, line) in data.iter().zip(&text).skip(1) {
        let numbers = line.split(',').map_while(|cell| cell.parse::<f64>().ok());
        let numbers: Vec<Data> = numbers.map(Data::Float).collect();
        assert!(numbers.len() > 3 && cells.starts_with(&numbers), "{line}");
    }
    let video = about(&folder, "a.xlsx", "Video");
    assert_eq!(video, [super::CLIP]);
    let scale = about(&folder, "a.xlsx", "Scale");
    assert_eq!(scale, ["A line 260.0 pixels long was set as 1 m"]);
}

#[test]
fn a_workbook_of_one_object_says_that_there_are_others() {
    let folder = Folder::new("one of two");
    folder.save("two", &made_up(&["Ball", "=1+1"]));
    folder.save("one", &made_up(&["Ball"]));
    let said = folder.fails(1, &["export", "two", "--table", "a.xlsx"]);
    assert!(said.contains("several objects to choose from"), "{said}");
    assert!(!folder.0.join("a.xlsx").exists());
    let export = ["export", "two", "--object-number", "2", "--table", "b.xlsx"];
    folder.works(&export);
    let notes = about(&folder, "b.xlsx", "Note").join("\n");
    assert!(notes.contains("Only \"=1+1\" is in this file."), "{notes}");
    folder.works(&["export", "one", "--table", "c.xlsx"]);
    let notes = about(&folder, "c.xlsx", "Note").join("\n");
    assert!(!notes.contains("is in this file"), "{notes}");
}

/// Before any time is spent on tracking.
#[test]
fn a_name_that_does_not_say_what_to_make_is_refused() {
    let folder = Folder::with_clip("no ending");
    folder.save("a", &made_up(&["Ball"]));
    for name in ["table", "table.xls", "table.motion"] {
        for args in [
            with(&["--table", name]),
            vec!["export", "a", "--table", name],
        ] {
            let said = folder.fails(1, &args);
            assert!(said.contains(".csv or .xlsx, such as table.csv"), "{said}");
            assert!(!said.contains("Following"), "{said}");
            assert!(!folder.0.join(name).exists());
        }
    }
    let both = ["export", "a", "--table", "a.xlsx", "--csv", "a.csv"];
    assert!(folder.fails(2, &both).contains("cannot be used with"));
    fs::write(folder.0.join("mine.xlsx"), "mine").unwrap();
    let said = folder.fails(1, &["export", "a", "--table", "mine.xlsx"]);
    assert!(said.contains("already exists"), "{said}");
    assert_eq!(folder.read("mine.xlsx"), "mine");
    let same = with(&["--table", "new.xlsx", "--project", "./new.xlsx"]);
    assert!(folder.fails(1, &same).contains("different names"));
}

/// What a student wrote about a frame is in every kind of table, and starts no formula.
#[test]
fn notes_on_frames_are_in_every_table() {
    let folder = Folder::new("notes");
    let mut project = made_up(&["Ball"]);
    let (first, mark) = project.objects[0].marks.first_key_value().unwrap();
    let (first, time) = (*first, mark.time);
    project.write_note(first, time, "=1+1, \"off\"").unwrap();
    folder.save("a", &project);
    folder.works(&["export", "a", "--table", "a.csv"]);
    folder.works(&["export", "a", "--table", "a.xlsx"]);
    let printed = folder.works(&["export", "a"]).results;
    assert!(printed.contains("My note"), "{printed}");
    let text = folder.read("a.csv");
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].contains("My note"), "{}", lines[0]);
    assert!(lines[1].contains("\"'=1+1, \"\"off\"\"\""), "{}", lines[1]);
    let data = sheet(&folder, "a.xlsx", "Data");
    let column = data[0].iter().position(|cell| *cell == *"My note");
    assert!(matches!(&data[1][column.unwrap()], Data::String(text) if text.contains("=1+1")));
}
