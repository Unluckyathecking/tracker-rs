//! The worked example in `docs/ARCHITECTURE.md` agrees with the code.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The steps for adding a curve.
fn example() -> String {
    let text = fs::read_to_string(root().join("docs/ARCHITECTURE.md")).unwrap();
    let (_, example) = text.split_once("## Example: add your own curve").unwrap();
    example.to_owned()
}

/// Every Rust file below a folder, as its path from the root and its text.
fn sources(folder: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(root().join(folder)).unwrap() {
        let entry = entry.unwrap();
        let path = format!("{folder}/{}", entry.file_name().to_str().unwrap());
        if entry.file_type().unwrap().is_dir() {
            found.extend(sources(&path));
        } else if path.ends_with(".rs") {
            found.push((path, fs::read_to_string(entry.path()).unwrap()));
        }
    }
    found
}

fn program() -> Vec<(String, String)> {
    ["crates/core/src", "crates/cli/src", "crates/app/src"]
        .into_iter()
        .flat_map(sources)
        .collect()
}

/// Line breaks and indents do not matter.
fn flat(code: &str) -> String {
    code.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_code_shown_is_in_the_program() {
    let example = example();
    let program: Vec<String> = program().iter().map(|(_, text)| flat(text)).collect();
    let shown: Vec<&str> = example
        .split("```rust")
        .skip(1)
        .map(|rest| rest.split_once("```").unwrap().0)
        .collect();
    assert!(!shown.is_empty());
    for code in shown {
        let is_there = program.iter().any(|text| text.contains(&flat(code)));
        assert!(is_there, "docs/ARCHITECTURE.md shows old code: {code}");
    }
}

/// A curve must be added wherever this one is, by its name in the code or in the
/// list that the command line shows.
#[test]
fn every_file_that_knows_the_curves_is_named() {
    let example = example();
    let named: BTreeSet<&str> = example
        .split("](../")
        .skip(1)
        .map(|rest| rest.split_once(')').unwrap().0)
        .collect();
    for path in &named {
        assert!(root().join(path).is_file(), "there is no {path}");
    }
    for (path, text) in program() {
        if text.contains("::Exponential") || text.contains("damped-sine") {
            let is_named = named.contains(path.as_str());
            assert!(is_named, "docs/ARCHITECTURE.md does not mention {path}");
        }
    }
}
