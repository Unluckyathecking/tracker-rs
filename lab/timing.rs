//! How long the tracker takes over one picture, for made-up balls of three sizes.

use std::time::Instant;
use tracker_core::geom::Point;
use tracker_core::synth::{Pose, Scene};
use tracker_core::track::{Object, Tracker};

fn main() {
    for (radius, speed) in [(20.0, 15.0), (60.0, 30.0), (200.0, 30.0)] {
        let scene = Scene {
            width: 1920,
            height: 1080,
            radius,
            noise: 2.0,
            ..Scene::default()
        };
        let pose = |k: usize| Pose {
            centre: Point::new(400.0 + speed * k as f64, 500.0),
            angle: 0.05 * k as f64,
        };
        let pictures: Vec<_> = (0..25).map(|k| scene.render(pose(k), k as u64)).collect();
        for _ in 0..3 {
            let object = Object::sized(&pictures[0], pose(0).centre, radius);
            let mut tracker = Tracker::new(&pictures[0], object, 0.0).expect("something to see");
            let (mut spent, mut found) = (0.0, 0);
            for (k, picture) in pictures.iter().enumerate().skip(1) {
                let picture = picture.clone();
                let began = Instant::now();
                let step = tracker.step(picture, k as f64 / 30.0);
                spent += began.elapsed().as_secs_f64();
                found += usize::from(step.is_ok());
            }
            println!("{radius} {:.4} {found}", 1000.0 * spent / 24.0);
        }
    }
}
