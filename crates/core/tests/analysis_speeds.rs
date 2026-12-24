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

/// How many times wider than the real error each kind may be. Without a link between frames
/// they come close to this. Over 31 of the 40 points the smoothing also leaves room for a
/// bend that they can't rule out, which is most at the end. That is the safe side.
fn widest(name: &str) -> f64 {
    let over_all = name.contains("31 points");
    match (over_all, name.contains("at the end")) {
        (false, _) => 3.0,
        (true, false) => 7.0,
        (true, true) if name.starts_with("vy") => 8.0,
        (true, true) => 15.0,
    }
}

/// Made-up strengths, not ones measured in videos.
#[test]
fn speeds_hold_however_far_the_errors_of_neighbours_go_together() {
    for (name, coverage) in [0.0, 0.2, 0.45, 0.7, 0.85].into_iter().flat_map(speeds) {
        coverage.check_width(&name, widest(&name));
    }
}
