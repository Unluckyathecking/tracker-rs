//! Not for merging. Projects with their own videos, published for reuse.

use super::Folder;
use std::fmt::Write as _;
use std::fs;
use std::process::Command;

fn fetch(url: &str, folder: &Folder, name: &str) {
    let got = Command::new("curl")
        .args([
            "-fsSL",
            "--retry",
            "3",
            "--max-time",
            "300",
            "-o",
            name,
            url,
        ])
        .current_dir(&folder.0)
        .status()
        .unwrap();
    assert!(got.success(), "{url}");
}

#[test]
fn real_pairs() {
    let mut told = String::new();
    for (project, video) in PAIRS {
        let folder = Folder::new("pairs");
        fetch(project, &folder, "old");
        let mut args = vec!["import", "old", "--project", "new.motion"];
        if !video.is_empty() {
            fetch(video, &folder, "clip.mp4");
            args.extend(["--video", "clip.mp4"]);
        }
        let said = folder.run(&args);
        writeln!(told, "PAIR {project}\n  code {:?}", said.code).unwrap();
        for file in fs::read_dir(&folder.0).unwrap() {
            let name = file.unwrap().file_name().into_string().unwrap();
            if name.ends_with(".mp4") {
                write!(told, "  ours {}", folder.run(&["info", &name]).results).unwrap();
            }
        }
        for line in said.results.lines().chain(said.notes.lines()) {
            writeln!(told, "    {line:.200}").unwrap();
        }
    }
    panic!("REPORT\n{told}");
}

const PAIRS: [(&str, &str); 10] = [
    (
        "https://zenodo.org/records/10911880/files/European%20red%20wood%20ant%202012-11-28%2006.trk?download=1",
        "https://zenodo.org/records/10911880/files/European%20red%20wood%20ant%202012-11-28%2006.mp4?download=1",
    ),
    (
        "https://zenodo.org/records/10911880/files/Hierodula%203-2%202020-12-07.trk?download=1",
        "https://zenodo.org/records/10911880/files/Hierodula%203-2%202020-12-07.mp4?download=1",
    ),
    (
        "https://zenodo.org/records/10911880/files/Springtail%202020-12-03.trk?download=1",
        "https://zenodo.org/records/10911880/files/Springtail%202020-12-03.mp4?download=1",
    ),
    (
        "https://zenodo.org/records/10911880/files/Tropidacris%20cristata%201%202020-30-11.trk?download=1",
        "https://zenodo.org/records/10911880/files/Tropidacris%20cristata%201%202020-30-11.mp4?download=1",
    ),
    (
        "https://zenodo.org/records/25400296/files/tracker%20deney%20videosu.trz?download=1",
        "",
    ),
    (
        "https://raw.githubusercontent.com/LuigiToby/IMEC2540/65dc35e106f7c2d7d3f2a3cf2d7e02a7a23044b2/complemetaria/lab1/rombo.trk",
        "https://raw.githubusercontent.com/LuigiToby/IMEC2540/65dc35e106f7c2d7d3f2a3cf2d7e02a7a23044b2/complemetaria/lab1/rombo.mp4",
    ),
    (
        "https://raw.githubusercontent.com/LuigiToby/IMEC2540/65dc35e106f7c2d7d3f2a3cf2d7e02a7a23044b2/complemetaria/lab1/rombo.trz",
        "",
    ),
    (
        "https://raw.githubusercontent.com/chechugador/MMR/6de21762b9f14dfa71fa3f28c1f64fcf8959c49e/Videos%20Tracker/Caballo/caballo.trk",
        "https://raw.githubusercontent.com/chechugador/MMR/6de21762b9f14dfa71fa3f28c1f64fcf8959c49e/Videos%20Tracker/Videos%20Originales/video-caballo.mp4",
    ),
    (
        "https://raw.githubusercontent.com/chechugador/MMR/6de21762b9f14dfa71fa3f28c1f64fcf8959c49e/Videos%20Tracker/Canguro/canguro.trk",
        "https://raw.githubusercontent.com/chechugador/MMR/6de21762b9f14dfa71fa3f28c1f64fcf8959c49e/Videos%20Tracker/Videos%20Originales/kangaroo-hopping-away.mp4",
    ),
    (
        "https://raw.githubusercontent.com/chechugador/MMR/6de21762b9f14dfa71fa3f28c1f64fcf8959c49e/Videos%20Tracker/Cheetah/cheetah.trk",
        "https://raw.githubusercontent.com/chechugador/MMR/6de21762b9f14dfa71fa3f28c1f64fcf8959c49e/Videos%20Tracker/Videos%20Originales/cheetah.mp4",
    ),
];
