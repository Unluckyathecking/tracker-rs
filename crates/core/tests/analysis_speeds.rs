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
    let kinds = [("vy", Quantity::Vy), ("ay", Quantity::Ay)];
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

/// Made-up strengths, not ones measured in videos.
#[test]
fn speeds_hold_however_far_the_errors_of_neighbours_go_together() {
    let held: Vec<_> = [0.0, 0.2, 0.45, 0.7, 0.85]
        .into_iter()
        .flat_map(speeds)
        .collect();
    let wrong: Vec<_> = held
        .iter()
        .filter(|(name, c)| c.share(name) < 0.92)
        .collect();
    let names: Vec<_> = wrong.iter().map(|(name, _)| name).collect();
    for (name, coverage) in &held {
        coverage.width(name);
    }
    assert!(names.is_empty(), "{names:#?}");
}
