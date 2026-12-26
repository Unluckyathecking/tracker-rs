//! Curves through places of which some were followed and the others put by hand, as when
//! somebody carries on by hand where following lost the object.

mod throw;

use throw::{CLICK, Coverage, G, HEIGHT, analyse, error, follow_linked, mark, project, time};
use tracker_core::analysis::Quantity;
use tracker_core::project::Project;
use tracker_core::stats::{Reading, gradient, summarise};
use tracker_core::synth::Noise;

const CLIPS: usize = 1200;
const LINKS: [f64; 3] = [0.0, 0.45, 0.85];

/// `followed` frames from one click and `by_hand` more, before them or after. The clicks are
/// off by `scatter`.
fn clip(
    [followed, by_hand]: [usize; 2],
    is_hand_first: bool,
    [link, scatter]: [f64; 2],
    rng: &mut Noise,
) -> Project {
    let (from, hand_from) = if is_hand_first {
        (by_hand, 0)
    } else {
        (0, followed)
    };
    let mut marks = follow_linked(from..from + followed, 0, link, rng);
    for frame in hand_from..hand_from + by_hand {
        marks.push(mark(frame, error(rng, scatter), CLICK, None));
    }
    project(marks)
}

#[test]
fn g_holds_whatever_the_share_of_places_by_hand() {
    let missed = |sizes| {
        let mut missed = Vec::new();
        for link in LINKS {
            for (is_hand_first, scatter) in [(false, CLICK), (true, CLICK), (false, CLICK / 2.0)] {
                let mut rng = Noise::new(9_100);
                let mut held = Coverage::default();
                for _ in 0..CLIPS {
                    let project = clip(sizes, is_hand_first, [link, scatter], &mut rng);
                    held.add(analyse(&project).fit(HEIGHT).unwrap().parameters[2], -G);
                }
                let name = format!(
                    "g, {sizes:?} followed and by hand, link {link}, hand first {is_hand_first}, \
                     clicks {scatter} px"
                );
                held.width(&name);
                if held.share(&name) < 0.92 {
                    missed.push(name);
                }
            }
        }
        missed
    };
    let missed: Vec<String> = std::thread::scope(|scope| {
        [[4, 10], [10, 5], [10, 10], [20, 10], [40, 20]]
            .map(|sizes| scope.spawn(move || missed(sizes)))
            .into_iter()
            .flat_map(|one| one.join().unwrap())
            .collect()
    });
    assert!(missed.is_empty(), "{missed:#?}");
}

#[test]
fn gradients_and_means_hold_where_following_gives_way_to_places_by_hand() {
    for link in LINKS {
        let mut rng = Noise::new(9_200);
        let [mut slope, mut mean]: [Coverage; 2] = Default::default();
        for _ in 0..CLIPS {
            let analysis = analyse(&clip([10, 10], false, [link, CLICK], &mut rng));
            let (times, heights) = analysis.readings(Quantity::Y);
            // Between the last place that was followed and the first by hand.
            let at = time(9) + 0.5 * time(1);
            let found = gradient(&times, &heights, at, 7).unwrap().reading;
            slope.add(found.measured(), 1275.0 - G * at);
            let real = |t: &f64| Reading::exact(throw::place(*t).y);
            let real: Vec<Reading> = times.iter().map(real).collect();
            let of = |readings: &[Reading]| summarise(readings).unwrap().mean;
            mean.add(of(&heights).measured(), of(&real).value);
        }
        for (name, held) in [("gradient", slope), ("mean height", mean)] {
            let share = held.share(&format!("{name} beside places by hand, link {link}"));
            assert!(share >= 0.92, "{name}, link {link}: {share}");
        }
    }
}
