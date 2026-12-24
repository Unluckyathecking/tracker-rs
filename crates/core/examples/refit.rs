//! Lab: fit saved tracks again. Reads `scene,frame,time,x,y,sigma x,sigma y,run,radius`
//! and `scene,go` from two files.
use std::collections::BTreeMap;
use tracker_core::fit::Model;
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let read = |path: &str| -> Vec<Vec<f64>> {
        let text = std::fs::read_to_string(path).unwrap();
        let line = |l: &str| l.split(',').map(|v| v.parse().unwrap()).collect();
        text.lines().map(line).collect()
    };
    let mut scenes: BTreeMap<usize, Vec<Vec<f64>>> = BTreeMap::new();
    for row in read(&args[0]) {
        scenes.entry(row[0] as usize).or_default().push(row);
    }
    let go: BTreeMap<usize, f64> = read(&args[1])
        .iter()
        .map(|r| (r[0] as usize, r[1]))
        .collect();
    for (scene, rows) in scenes {
        let mut project = Project::new(Clip {
            name: "fall.mp4".into(),
            width: 200,
            height: 1000,
            frames: 1 + rows.iter().map(|r| r[1] as usize).max().unwrap(),
            rate: args[2].parse().unwrap(),
        });
        project.objects = vec![TrackedObject::new("Ball")];
        for r in &rows {
            let cov = Cov2 {
                xx: r[5] * r[5],
                yy: r[6] * r[6],
                ..Cov2::default()
            };
            let mark = Mark {
                cov,
                run: Some(r[7] as u32),
                ..Mark::by_hand(r[2], Point::new(r[3], r[4]), r[8])
            };
            project.put(0, r[1] as usize, mark);
        }
        let analysis = project.analyse(&project.objects[0]).unwrap();
        for row in &analysis.rows {
            let y = row.state.position.y;
            println!(
                "P|{scene}|{}|{:?}|{}|{}|{}",
                row.frame, row.run, row.state.time, y.value, y.sigma
            );
        }
        for (what, from) in [("release", go[&scene]), ("whole", -1.0)] {
            let choice = FitChoice {
                axis: Axis::Y,
                model: Model::Parabola,
                between: Some((from, 1e9)),
            };
            match analysis.fit_with_notes(choice) {
                Ok((fit, notes)) => {
                    let g = fit.parameters[2];
                    let shown = format!("{fit:?}");
                    let doubts = shown.split_once("doubts: ").map_or("none", |(_, d)| d);
                    println!(
                        "{scene}|{what}|{}|{}|{}|{}|{}|{}",
                        g.value,
                        g.sigma,
                        fit.rms,
                        doubts.trim_end_matches(" }"),
                        notes.join(" "),
                        analysis.notes.join(" ")
                    );
                }
                Err(why) => println!("{scene}|{what}|nan|nan|nan|{why}||"),
            }
        }
    }
}
