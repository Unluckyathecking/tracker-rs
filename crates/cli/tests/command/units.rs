//! The files that the command line writes are in the units that were chosen in the window.

use super::Folder;
use super::same::fall;
use tracker_core::notation::{Time, Units};
use tracker_core::project::UNITS;

#[test]
fn a_project_is_exported_in_the_units_it_was_given() {
    let folder = Folder::new("units");
    let mut project = fall::fall();
    folder.save("usual.motion", &project);
    let units = Units {
        time: Time::Milliseconds,
        ..Units::default()
    };
    project.set_part(UNITS, &units).unwrap();
    folder.save("ms.motion", &project);
    let usual = folder.works(&["export", "usual.motion"]);
    let said = folder.works(&["export", "ms.motion"]);
    assert!(usual.results.contains("m s⁻¹") && !usual.results.contains("ms⁻¹"));
    assert!(said.results.contains("\"t / ms\""), "{}", said.results);
    assert!(said.results.contains("m ms⁻¹"));
    assert!(said.notes.contains("m/ms"), "{}", said.notes);

    // Units that nobody knows are said, and the table is the usual one.
    let file = folder.0.join("ms.motion");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("\"ms\""));
    std::fs::write(&file, text.replace("\"ms\"", "\"fortnight\"")).unwrap();
    let damaged = folder.works(&["export", "ms.motion"]);
    assert_eq!(damaged.results, usual.results);
    let note = "The units chosen in this project cannot be read";
    assert!(damaged.notes.contains(note), "{}", damaged.notes);
}
