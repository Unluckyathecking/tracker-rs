//! Lab: g from falls whose places have exactly the error that they state, without any picture.

use tracker_core::fit::{Doubt, Model};
use tracker_core::geom::{Cov2, Point};
use tracker_core::project::{Axis, Clip, FitChoice, Mark, Project, TrackedObject};
use tracker_core::synth::Noise;

/// A fall as the counted clips have it: radius 14 to 24, 650 to 1000 px to a metre, 1000 px high.
/// Stated errors grow with the smear, from 0.01 px at rest to about 0.12 px at one radius.
fn clip(rate: f64, link: f64, more: f64, rng: &mut Noise) -> (Project, f64, usize) {
    let radius = 14.0 + 10.0 * rng.uniform();
    let gain = 9.81 * (650.0 + 350.0 * rng.uniform()) / (rate * rate);
    let shutter = 0.3 + 0.3 * rng.uniform();
    let top = 2.0 * radius + 10.0;
    let frames = 200;
    let mut project = Project::new(Clip {
        name: "a.mp4".into(),
        width: 200,
        height: 1000,
        frames,
        rate,
    });
    project.objects.push(TrackedObject::new("Ball"));
    let (mut off, mut n) = (0.0, 0);
    for k in 0..frames {
        let t = k as f64;
        let y = top + 0.5 * gain * t * t;
        if y > 1000.0 - radius {
            break;
        }
        let stated = 0.01 + 0.11 * gain * t * shutter / radius;
        let new = if k == 0 {
            1.0
        } else {
            (1.0 - link * link).sqrt()
        };
        off = off * link + new * rng.gaussian();
        let cov = if k == 0 {
            Cov2::default()
        } else {
            Cov2::round(stated)
        };
        let mark = Mark {
            cov,
            run: Some(0),
            ..Mark::by_hand(t / rate, Point::new(100.0, y + more * stated * off), radius)
        };
        project.put(0, k, mark);
        n += 1;
    }
    (project, -gain * rate * rate, n)
}

#[test]
fn count() {
    const CLIPS: usize = 2000;
    for rate in [60.0, 30.0] {
        for link in [0.0, 0.5, 0.85, 0.95] {
            for more in [1.0, 2.0] {
                let mut rng = Noise::new(90_000 + (100.0 * link) as u64 + rate as u64);
                let (mut held, mut silent, mut unknown, mut points) = (0, 0, 0, 0);
                let mut wide = Vec::new();
                for _ in 0..CLIPS {
                    let (project, truth, n) = clip(rate, link, more, &mut rng);
                    let analysis = project.analyse(&project.objects[0]).unwrap();
                    let choice = FitChoice {
                        axis: Axis::Y,
                        model: Model::Parabola,
                        between: None,
                    };
                    let fit = analysis.fit(choice).unwrap();
                    let g = fit.parameters[2];
                    let is_in = (g.value - truth).abs() < 1.96 * g.sigma;
                    let misses = fit.doubts.contains(&Doubt::Misses);
                    held += usize::from(is_in);
                    unknown += usize::from(misses);
                    silent += usize::from(!is_in && !misses);
                    points += n;
                    wide.push(196.0 * g.sigma / truth.abs());
                }
                wide.sort_by(f64::total_cmp);
                println!(
                    "IDEAL {rate}/s link {link} error {more} x stated: holds {:.1} %, wrong with no 'not known' {:.1} %, not known {:.1} %, half-width {:.3} %, places {:.0}",
                    100.0 * held as f64 / CLIPS as f64,
                    100.0 * silent as f64 / CLIPS as f64,
                    100.0 * unknown as f64 / CLIPS as f64,
                    wide[CLIPS / 2],
                    points as f64 / CLIPS as f64
                );
            }
        }
    }
}
