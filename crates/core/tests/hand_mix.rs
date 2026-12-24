//! Lab: g over places followed from one click with more by hand before or after them.

mod throw;

use throw::{CLICK, Coverage, G, HEIGHT, analyse, error, follow_linked, mark, project};
use tracker_core::synth::Noise;

#[test]
fn count() {
    const CLIPS: usize = 4000;
    for [followed, by_hand] in [[4, 5], [4, 10], [10, 5], [10, 10], [20, 10], [40, 20]] {
        for link in [0.0, 0.45, 0.85] {
            for (is_hand_first, better) in [(false, 1.0), (true, 1.0), (false, 2.0), (true, 2.0)] {
                let mut rng = Noise::new(61_000 + followed as u64 * 100 + by_hand as u64);
                let mut held = Coverage::default();
                let mut without = 0;
                for _ in 0..CLIPS {
                    let (from, hand_from) = if is_hand_first {
                        (by_hand, 0)
                    } else {
                        (0, followed)
                    };
                    let mut marks = follow_linked(from..from + followed, 0, link, &mut rng);
                    for frame in hand_from..hand_from + by_hand {
                        marks.push(mark(frame, error(&mut rng, CLICK / better), CLICK, None));
                    }
                    match analyse(&project(marks)).fit(HEIGHT) {
                        Ok(fit) => held.add(fit.parameters[2], -G),
                        Err(_) => without += 1,
                    }
                }
                let name = format!(
                    "{followed}+{by_hand} link {link} hand first {is_hand_first} clicks {better} x better"
                );
                let share = 100.0 * held.share(&name);
                let wide = held.width(&name);
                println!("HANDMIX {name}: {share:.1} %, {wide:.2} times, no curve {without}");
            }
        }
    }
}
