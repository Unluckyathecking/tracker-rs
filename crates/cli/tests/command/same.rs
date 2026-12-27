//! The command line gives the same values and uncertainties as every other export.

#[path = "../../../core/tests/fall/mod.rs"]
pub mod fall;

use super::Folder;
use fall::{analyse, check_table, curve};
use tracker_core::table::Decimal;

/// `track` prints its curve and writes its table with the same functions.
#[test]
fn a_saved_fall_is_exported_with_the_same_errors() {
    let folder = Folder::new("same");
    let project = fall::fall();
    folder.save("fall.motion", &project);
    let analysis = analyse(&project);
    let printed = folder.works(&["export", "fall.motion"]);
    let written = folder.works(&["export", "fall.motion", "--csv", "fall.csv"]);
    check_table(&printed.results, ',', &analysis);
    check_table(&folder.read("fall.csv"), ',', &analysis);
    for text in [printed.notes, written.results] {
        let numbers = text.lines().filter(|line| line.starts_with("  "));
        let numbers: Vec<&str> = numbers
            .filter_map(|line| line.split(" = ").nth(1))
            .collect();
        let expected = curve(&project);
        assert_eq!(numbers.len(), expected.len(), "{text}");
        for (number, value) in numbers.into_iter().zip(expected) {
            let value = value.rounded(Decimal::Point);
            assert!(
                number.starts_with(&format!("{value} m")),
                "{number}: {value}"
            );
        }
    }
}
