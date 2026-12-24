//! How often the speeds and accelerations in the table are as certain as they say, when
//! tracking puts neighbouring frames off together.

mod throw;

use throw::{Coverage, G, analyse, follow_linked, project, time};
use tracker_core::analysis::Quantity;
use tracker_core::synth::Noise;

const CLIPS: usize = 6000;
const FRAMES: usize = 40;

/// Speed and acceleration at two places of a clip, for a link between neighbouring frames
/// and a number of points that each is smoothed over.
fn speeds(link: f64, window: usize) -> Vec<(String, Coverage)> {
    let places = [("mid-clip", FRAMES / 2), ("at the end", FRAMES - 1)];
    let kinds = [("speed", Quantity::Vy), ("acceleration", Quantity::Ay)];
    let mut held: Vec<(String, Coverage)> = places
        .iter()
        .flat_map(|(place, _)| kinds.map(|(kind, _)| format!("{kind} {place}")))
        .map(|name| (name, Coverage::default()))
        .collect();
    let mut rng = Noise::new(41);
    for _ in 0..CLIPS {
        let mut project = project(follow_linked(0..FRAMES, 0, link, &mut rng));
        project.window = window;
        let analysis = analyse(&project);
        for (k, (_, frame)) in places.iter().enumerate() {
            let row = &analysis.rows[*frame];
            let truth = [1275.0 - G * time(*frame), -G];
            for (j, (_, quantity)) in kinds.iter().enumerate() {
                let found = analysis.value(row, *quantity).unwrap();
                held[2 * k + j].1.add(found, truth[j]);
            }
        }
    }
    held
}

#[test]
fn measure() {
    for link in [0.0, 0.2, 0.45] {
        for window in [7, 31] {
            for (name, coverage) in speeds(link, window) {
                coverage.share(&format!("SPEED {name}, over {window} points, link {link}"));
            }
        }
    }
    panic!("to show the rows");
}
