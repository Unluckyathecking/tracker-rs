//! How often the speeds and accelerations in the table are as certain as they say.

mod throw;

use throw::{Coverage, G, analyse, follow_linked, project, time};
use tracker_core::analysis::Quantity;
use tracker_core::synth::Noise;

const CLIPS: usize = 6000;
const FRAMES: usize = 40;

/// The usual smoothing, and the most there is.
const WINDOWS: [usize; 2] = [7, 31];

/// Speed and acceleration in the middle and at the end of a clip followed from one click,
/// for each smoothing. `link` is between the errors of neighbouring frames.
fn speeds(link: f64) -> Vec<(String, Coverage)> {
    let places = [("mid-clip", FRAMES / 2), ("at the end", FRAMES - 1)];
    let kinds = [("speed", Quantity::Vy), ("acceleration", Quantity::Ay)];
    let mut rng = Noise::new(41);
    let mut held: Vec<(String, Coverage)> = Vec::new();
    for _ in 0..CLIPS {
        let mut project = project(follow_linked(0..FRAMES, 0, link, &mut rng));
        let mut found = Vec::new();
        for window in WINDOWS {
            project.window = window;
            let analysis = analyse(&project);
            for (place, frame) in places {
                let truth = [1275.0 - G * time(frame), -G];
                for ((kind, quantity), truth) in kinds.into_iter().zip(truth) {
                    let value = analysis.value(&analysis.rows[frame], quantity).unwrap();
                    let name = format!("{kind} {place} over {window} points, link {link}");
                    found.push((name, value, truth));
                }
            }
        }
        held.resize_with(found.len(), Default::default);
        for ((label, coverage), (name, value, truth)) in held.iter_mut().zip(found) {
            *label = name;
            coverage.add(value, truth);
        }
    }
    held
}

#[test]
fn measure() {
    for (name, coverage) in [0.0, 0.2, 0.45].into_iter().flat_map(speeds) {
        coverage.share(&name);
    }
    panic!("on purpose");
}
