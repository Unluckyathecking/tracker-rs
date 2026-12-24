//! g from a line through the velocity column, beside a parabola through the places.

use std::collections::BTreeMap;
use tracker_core::analysis::Quantity;
use tracker_core::fit::{Datum, Doubt, Model, fit};
use tracker_core::geom::{Measured, Point, small_sample_widening};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

const TRIES: u32 = 4000;
const SCALE: f64 = 400.0;
const G: f64 = -9.81 * SCALE;

#[derive(Default)]
struct Tally {
    held: u32,
    doubted: u32,
    wide: Vec<f64>,
    errors: Vec<f64>,
}

impl Tally {
    fn add(&mut self, m: Measured, doubted: bool) {
        self.held += u32::from((m.value - G).abs() < 1.96 * m.sigma);
        self.doubted += u32::from(doubted);
        self.wide.push(196.0 * m.sigma / G.abs());
        self.errors.push(100.0 * (m.value - G).abs() / G.abs());
    }

    fn text(&mut self) -> String {
        self.wide.sort_by(f64::total_cmp);
        self.errors.sort_by(f64::total_cmp);
        let n = self.wide.len();
        format!(
            "held {:.1} | stated ± {:.2} % | 95 % of errors within {:.2} % | doubt {:.0} %",
            100.0 * f64::from(self.held) / n as f64,
            self.wide[n / 2],
            self.errors[n * 95 / 100],
            100.0 * f64::from(self.doubted) / n as f64
        )
    }
}

/// As a spreadsheet does it: every point counts the same.
fn plain(data: &[Datum]) -> Measured {
    let n = data.len() as f64;
    let mean = |f: fn(&Datum) -> f64| data.iter().map(f).sum::<f64>() / n;
    let (t, v) = (mean(|d| d.time), mean(|d| d.value));
    let square: f64 = data.iter().map(|d| (d.time - t).powi(2)).sum();
    let slope = data
        .iter()
        .map(|d| (d.time - t) * (d.value - v))
        .sum::<f64>()
        / square;
    let left: f64 = data
        .iter()
        .map(|d| (d.value - v - slope * (d.time - t)).powi(2))
        .sum();
    let sigma = (left / (n - 2.0) / square).sqrt();
    Measured::new(slope, sigma * small_sample_widening(data.len() - 2))
}

fn main() {
    let mut rng = Noise::new(77_001);
    let last = (2.0 / 9.81_f64).sqrt();
    for rate in [30.0, 60.0] {
        for click in [0.5, 1.0] {
            for n in [6, 7, 10, 13, 25] {
                let mut kinds: BTreeMap<&str, Tally> = BTreeMap::new();
                for _ in 0..TRIES {
                    let release = 2.0 + rng.uniform();
                    let to = (release + last * rate).floor() as usize;
                    let there = to - 2;
                    if there < n {
                        continue;
                    }
                    let clip = Clip {
                        name: "a.mp4".into(),
                        width: 1920,
                        height: 1080,
                        frames: 500,
                        rate,
                    };
                    let mut project = Project::new(clip);
                    project.calibration.origin = Some(Point::new(0.0, 1080.0));
                    project.objects.push(TrackedObject::new("Ball"));
                    for i in 0..n {
                        let frame = 3 + (i * (there - 1) + (n - 1) / 2) / (n - 1);
                        let t = (frame as f64 - release) / rate;
                        let off = Point::new(rng.gaussian(), rng.gaussian()) * click;
                        let pixel = Point::new(300.0, 180.0 - G * t * t / 2.0) + off;
                        project.put(0, frame, Mark::by_hand(frame as f64 / rate, pixel, 14.0));
                    }
                    let analysis = project.analyse(&project.objects[0]).unwrap();
                    let choice = FitChoice {
                        axis: Axis::Y,
                        model: Model::Parabola,
                        between: None,
                    };
                    let curve = analysis.fit(choice).unwrap();
                    kinds
                        .entry("places, parabola")
                        .or_default()
                        .add(curve.parameters[2], !curve.doubts.is_empty());
                    let speeds: Vec<Datum> = analysis
                        .rows
                        .iter()
                        .filter_map(|row| {
                            let v = analysis.value(row, Quantity::Vy)?;
                            Some(Datum {
                                time: row.state.time,
                                value: v.value,
                                sigma: v.sigma,
                            })
                        })
                        .collect();
                    match fit(Model::Line, &speeds) {
                        Ok(line) => kinds
                            .entry("speeds, program's line")
                            .or_default()
                            .add(line.parameters[1], line.doubts.contains(&Doubt::TooShort)),
                        Err(why) => println!("refused: {why}"),
                    }
                    kinds
                        .entry("speeds, spreadsheet's line")
                        .or_default()
                        .add(plain(&speeds), false);
                }
                for (kind, tally) in &mut kinds {
                    println!(
                        "ROW rate {rate} click {click} n {n} {kind} | clips {} | {}",
                        tally.wide.len(),
                        tally.text()
                    );
                }
            }
        }
    }
}
