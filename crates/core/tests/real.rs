//! Not for merging. Reads files that their owners have published for reuse.

use std::fmt::Write as _;
use std::io::Cursor;
use std::process::Command;
use std::sync::Arc;
use tracker_core::import::{Archive, is_zip, read};
use tracker_core::video::{Frames, Picture, Ratio, Source, Times, Video, VideoError};

#[derive(Debug)]
struct NoPictures;

impl Source for NoPictures {
    fn frames(&self, _: &Video, _: usize, _: Picture) -> Result<Frames, VideoError> {
        Err(VideoError::Unreadable("None.".into()))
    }
}

fn fetch(url: &str) -> Vec<u8> {
    let got = Command::new("curl")
        .args(["-fsSL", "--retry", "3", "--max-time", "120", url])
        .output()
        .unwrap();
    assert!(got.status.success(), "{url}");
    got.stdout
}

fn value(text: &str, name: &str, usual: f64) -> f64 {
    let Some(from) = text.find(&format!("name=\"{name}\"")) else {
        return usual;
    };
    let text = &text[from..];
    let text = &text[text.find('>').unwrap() + 1..];
    text[..text.find('<').unwrap()].parse().unwrap()
}

fn video(text: &str) -> Video {
    let base = Ratio {
        top: (value(text, "delta_t", 40.0) * 1e6).round() as i64,
        bottom: 1_000_000_000,
    };
    let frames = value(text, "video_framecount", 5000.0) as i64;
    let size = (
        value(text, "width", 640.0) as usize,
        value(text, "height", 480.0) as usize,
    );
    let times = Times::new(base, (0..frames).collect()).unwrap();
    Video::new("a.mp4".into(), size, times, Arc::new(NoPictures))
}

#[test]
fn published_files() {
    let mut said = String::new();
    for url in URLS {
        let mut bytes = fetch(url);
        writeln!(said, "FILE {url}").unwrap();
        if is_zip(&bytes) {
            let mut archive = Archive::open(Cursor::new(bytes)).unwrap();
            let mut video = Vec::new();
            archive.copy_video(&mut video).unwrap();
            writeln!(said, "  zip, video of {} bytes", video.len()).unwrap();
            bytes = archive.project().unwrap();
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let made = read(&bytes).and_then(|opened| opened.project(&video(&text)));
        let made = match made {
            Ok(made) => made,
            Err(why) => {
                writeln!(said, "  REFUSED {why}").unwrap();
                continue;
            }
        };
        let points: Vec<usize> = made.project.objects.iter().map(|o| o.marks.len()).collect();
        let scale = made.project.calibration.scale.is_some();
        writeln!(said, "  OPENED points {points:?} scale {scale}").unwrap();
        for line in &made.left_out {
            writeln!(said, "  - {line}").unwrap();
        }
        for line in &made.warnings {
            writeln!(said, "  ! {:.90}", line).unwrap();
        }
    }
    panic!("REPORT\n{said}");
}

#[test]
fn the_spring_has_the_numbers_that_its_owners_exported() {
    let table = String::from_utf8(fetch(SPRING_TABLE)).unwrap();
    let bytes = fetch(URLS[0]);
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let made = read(&bytes).unwrap().project(&video(&text)).unwrap();
    let rows = made.project.analyse(&made.project.objects[0]).unwrap().rows;
    let mut worst = [0.0_f64; 3];
    for (row, line) in rows.iter().zip(table.lines()) {
        let wanted: Vec<f64> = line
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect();
        let at = row.state.position;
        let shown = [row.state.time, at.x.value, at.y.value];
        for n in 0..3 {
            worst[n] = worst[n].max((shown[n] - wanted[n]).abs());
        }
    }
    panic!(
        "SPRING {} rows, {} in the table, worst {worst:?}",
        rows.len(),
        table.lines().count()
    );
}

const SPRING_TABLE: &str = "https://zenodo.org/records/25400296/files/spring_clean.dat?download=1";
const URLS: [&str; 31] = [
    "https://zenodo.org/records/25400296/files/WhatsApp%20Video%202026-11-20%20at%2023.12.51.trk?download=1",
    "https://zenodo.org/records/25400296/files/tracker%20deney%20videosu.trz?download=1",
    "https://zenodo.org/records/18045758/files/IMG1_2500.trk?download=1",
    "https://zenodo.org/records/10911880/files/European%20red%20wood%20ant%202012-11-28%2006.trk?download=1",
    "https://zenodo.org/records/10911880/files/Hierodula%203-2%202020-12-07.trk?download=1",
    "https://zenodo.org/records/10911880/files/Springtail%202020-12-03.trk?download=1",
    "https://zenodo.org/records/10911880/files/Tropidacris%20cristata%201%202020-30-11.trk?download=1",
    "https://raw.githubusercontent.com/LuigiToby/IMEC2540/HEAD/complemetaria/lab1/rombo.trk",
    "https://raw.githubusercontent.com/LuigiToby/IMEC2540/HEAD/complemetaria/lab1/tracker_lab1.trz",
    "https://raw.githubusercontent.com/Pelka/physics_projects/HEAD/practica_5/medio.trk",
    "https://raw.githubusercontent.com/Pelka/physics_projects/HEAD/practica_5/menor.trk",
    "https://raw.githubusercontent.com/antorresca/Robotica_Movil_251/HEAD/Tarea_Robot_Diferencial/Tracker/Trayectoria_Curva.trk",
    "https://raw.githubusercontent.com/antorresca/Robotica_Movil_251/HEAD/Tarea_Robot_Diferencial/Tracker/Trayectoria_Recta.trk",
    "https://raw.githubusercontent.com/chechugador/MMR/HEAD/Videos%20Tracker/Caballo/caballo.trk",
    "https://raw.githubusercontent.com/chechugador/MMR/HEAD/Videos%20Tracker/Canguro/canguro.trk",
    "https://raw.githubusercontent.com/chechugador/MMR/HEAD/Videos%20Tracker/Cheetah/cheetah.trk",
    "https://raw.githubusercontent.com/kaiuki2000/FC_vs._ZFC_Maglev/HEAD/Data/Aerodynamics/h-/A_h-_1.trk",
    "https://raw.githubusercontent.com/kaiuki2000/FC_vs._ZFC_Maglev/HEAD/Data/Aerodynamics/h-/A_h-_2.trk",
    "https://raw.githubusercontent.com/kaiuki2000/FC_vs._ZFC_Maglev/HEAD/Data/Aerodynamics/h-/A_h-_4.trk",
    "https://raw.githubusercontent.com/kaiuki2000/FC_vs._ZFC_Maglev/HEAD/Data/FC/FC_Long_1.trk",
    "https://raw.githubusercontent.com/kaiuki2000/FC_vs._ZFC_Maglev/HEAD/Data/FC/FC_Long_2.trk",
    "https://raw.githubusercontent.com/kaiuki2000/FC_vs._ZFC_Maglev/HEAD/Data/FC/FC_Long_3.trk",
    "https://raw.githubusercontent.com/kaiuki2000/FC_vs._ZFC_Maglev/HEAD/Data/ZFC/ZFC_h-_1.trk",
    "https://raw.githubusercontent.com/kaiuki2000/FC_vs._ZFC_Maglev/HEAD/Data/ZFC/ZFC_h-_2.trk",
    "https://raw.githubusercontent.com/kaiuki2000/FC_vs._ZFC_Maglev/HEAD/Data/ZFC/ZFC_h-_3.trk",
    "https://raw.githubusercontent.com/saktheeswaranswan/Autocad-short-cuts-no1-doobakoor/HEAD/autto-dobakoor.trk",
    "https://raw.githubusercontent.com/saktheeswaranswan/Autocad-short-cuts-no1-doobakoor/HEAD/autto.trk",
    "https://raw.githubusercontent.com/simplementeUnPorito/engineering-lab-notebook/HEAD/physics/physical-pendulum/tracker-data.trk",
    "https://raw.githubusercontent.com/simplementeUnPorito/engineering-lab-notebook/HEAD/physics/rolling-on-an-incline/tracker-data.trk",
    "https://raw.githubusercontent.com/simplementeUnPorito/engineering-lab-notebook/HEAD/physics/two-body-center-of-mass/tracker-data.trk",
    "https://raw.githubusercontent.com/tanius/openscad-models/HEAD/clamped_cradle/photogrammetry.trk",
];
