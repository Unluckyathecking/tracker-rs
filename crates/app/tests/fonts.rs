//! No student should see an empty box in place of a letter or a sign.

use eframe::egui::{FontFamily, FontId};
use egui_kittest::Harness;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use tracker_app::ui::theme;

/// What people type into names and units, and what units are printed with.
const TYPED: &str = "αβγδεζηθικλμνξοπρστυφχψωΓΔΘΛΞΠΣΦΨΩµ°′″·×÷±−–—≈≠≤≥√∞\
                     ⁰¹²³⁴⁵⁶⁷⁸⁹⁻½¼éèêëáàâäãåæçíîïñóôöõøœßúùûüÿ£€“”‘’…";

/// Wide signs that the export looks for at the start of a cell, where a spreadsheet would
/// take them for a formula. The program never shows them.
const ONLY_LOOKED_FOR: &str = "＋－＝＠";

/// Every character in the code of a folder, except for its tests and comments.
fn characters(folder: &Path, found: &mut BTreeSet<char>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let is_test = path.file_stem().is_some_and(|name| name == "tests");
        if is_test {
            continue;
        }
        if path.is_dir() {
            characters(&path, found);
        } else if path.extension().is_some_and(|ending| ending == "rs") {
            let text = fs::read_to_string(&path).unwrap();
            let code = text.split("#[cfg(test)]").next().unwrap();
            let lines = code.lines().filter(|l| !l.trim_start().starts_with("//"));
            found.extend(lines.flat_map(str::chars));
        }
    }
}

#[test]
fn the_fonts_have_every_character_the_program_shows() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut all: BTreeSet<char> = TYPED.chars().collect();
    characters(&here.join("src"), &mut all);
    characters(&here.join("../core/src"), &mut all);
    all.retain(|c| !ONLY_LOOKED_FOR.contains(*c));
    assert!(all.contains(&'⁻') && all.contains(&'π'));
    let window = Harness::builder()
        .with_context_setup(theme::apply)
        .build_ui(|_| {});
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        let font = FontId::new(14.0, family);
        let missing: Vec<char> = window.ctx.fonts_mut(|fonts| {
            let missing = |c: &&char| !c.is_control() && !fonts.has_glyph(&font, **c);
            all.iter().filter(missing).copied().collect()
        });
        assert!(missing.is_empty(), "{missing:?} in {:?}", font.family);
    }
}
