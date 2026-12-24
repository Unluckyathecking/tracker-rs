//! Time for one guess, on a runner.
use std::time::Instant;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::Noise;
use tracker_core::track::Object;

#[test]
fn cost() {
    for (width, height) in [(640, 480), (1920, 1080), (3840, 2160)] {
        for radius in [0.0, 8.0, 40.0, 150.0] {
            for lines in [false, true] {
                let centre = Point::new(width as f64 / 2.0, height as f64 / 2.0);
                let mut noise = Noise::new(7);
                let mut data: Vec<u8> = (0..width * height)
                    .map(|k| {
                        let p = Point::new((k % width) as f64 + 0.5, (k / width) as f64 + 0.5);
                        let wall = if lines && (p.x + 0.3 * p.y) % 37.0 < 9.0 {
                            180.0
                        } else {
                            100.0
                        };
                        let grey = if p.distance(centre) < radius {
                            220.0
                        } else {
                            wall
                        };
                        (grey + 2.0 * noise.gaussian()).clamp(0.0, 255.0) as u8
                    })
                    .collect();
                data.resize(Yuv::byte_len(width, height), 128);
                let image = Yuv::new(width, height, data).unwrap();
                let mut times: Vec<f64> = (0..45)
                    .map(|k| {
                        let click = centre + Point::new(0.03 * k as f64, 0.0);
                        let began = Instant::now();
                        std::hint::black_box(Object::guess(&image, click));
                        1e3 * began.elapsed().as_secs_f64()
                    })
                    .collect();
                times.sort_by(f64::total_cmp);
                println!(
                    "COST {width}x{height} radius {radius} lines {lines}: median {:.1} ms, most {:.1} ms",
                    times[22], times[44]
                );
            }
        }
    }
}
