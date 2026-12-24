//! Lab: a followed run with a lone place on each side, and clicks better than assumed.

mod throw;

use throw::{CLICK, G, HEIGHT, analyse, error, follow_linked, mark, project, time};
use tracker_core::project::FitChoice;
use tracker_core::synth::Noise;

#[test]
fn count() {
    const CLIPS: usize = 4000;
    for followed in [4, 6, 8, 12] {
        for better in [1.0, 2.0, 4.0] {
            for link in [0.0, 0.85] {
                let mut rng = Noise::new(60_000 + followed as u64);
                let (mut with, mut without) = (0, 0);
                for _ in 0..CLIPS {
                    let mut one = |frames: std::ops::Range<usize>, run: u32| {
                        let marks = follow_linked(frames, run, link, &mut rng);
                        // The same scatter about another click.
                        let first = marks[0].1.pixel;
                        let click = error(&mut rng, CLICK / better);
                        let (_, clean) = mark(marks[0].0, click, 0.0, Some(run));
                        let shift = clean.pixel - first;
                        let moved = marks.into_iter().map(move |(k, mut m)| {
                            m.pixel = m.pixel + shift;
                            (k, m)
                        });
                        moved.collect::<Vec<_>>()
                    };
                    let last = 4 + followed;
                    let marks = [one(0..4, 0), one(4..last, 1), one(last..last + 4, 2)].concat();
                    let analysis = analyse(&project(marks));
                    let holds = |from: usize, to: usize| {
                        let between = Some((time(from), time(to)));
                        let g = analysis
                            .fit(FitChoice { between, ..HEIGHT })
                            .map(|f| f.parameters[2]);
                        g.is_ok_and(|g| (g.value + G).abs() < 1.96 * g.sigma)
                    };
                    with += usize::from(holds(3, last));
                    without += usize::from(holds(4, last - 1));
                }
                println!(
                    "MIX followed {followed} clicks {better} x better link {link}: with lone places {:.1} %, followed run alone {:.1} %",
                    100.0 * with as f64 / CLIPS as f64,
                    100.0 * without as f64 / CLIPS as f64
                );
            }
        }
    }
}
