//! What another limit would cost, on scenes made at random. Only to be read.

use tracker_core::demo;
use tracker_core::follow::{Circle, Follower};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::Noise;
use tracker_core::track::{Guess, Object};
use tracker_core::video::{Picture, Video};

const WIDTH: usize = 480;
const HEIGHT: usize = 360;

/// A disc on a wall, and a smeared ball before it.
struct Shot {
    disc: (Point, f64, f64),
    ball: (Point, f64, f64),
    smear: Point,
}

impl Shot {
    fn paint(&self, noise: f64, seed: u64) -> Yuv {
        let mut random = Noise::new(seed);
        let mut data = Vec::with_capacity(Yuv::byte_len(WIDTH, HEIGHT));
        for j in 0..HEIGHT {
            for i in 0..WIDTH {
                let mut sum = 0.0;
                for k in 0..45 {
                    let inside = |n: usize| (n as f64 + 0.5) / 3.0;
                    let p = Point::new(i as f64 + inside(k % 3), j as f64 + inside(k / 3 % 3));
                    let part = (((k * 7) % 45) as f64 + 0.5) / 45.0 - 0.5;
                    sum += if p.distance(self.ball.0 + self.smear * part) < self.ball.1 {
                        self.ball.2
                    } else if p.distance(self.disc.0) < self.disc.1 {
                        self.disc.2
                    } else {
                        100.0
                    };
                }
                let grey = sum / 45.0 + noise * random.gaussian();
                data.push(grey.round().clamp(0.0, 255.0) as u8);
            }
        }
        data.resize(Yuv::byte_len(WIDTH, HEIGHT), 128);
        Yuv::new(WIDTH, HEIGHT, data).unwrap()
    }
}

#[test]
fn risk() {
    for seed in 0..1600u64 {
        let mut random = Noise::new(50_000 + seed);
        let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
        let middle = Point::new(within(200.0, 280.0), within(150.0, 210.0));
        let size = 16.0 * within(0.0, 1.95).exp();
        let radius = within(4.0, 12.0f64.min(0.5 * size));
        let turn = within(0.0, 6.28);
        let smear = Point::new(within(-10.0, 25.0).max(0.0), 0.0).rotated(turn);
        let place = middle + Point::new(within(0.0, 0.7) * size, 0.0).rotated(within(0.0, 6.28));
        let contrast = within(12.0, 110.0) * if within(0.0, 1.0) < 0.5 { 1.0 } else { -1.0 };
        let grey = if contrast > 0.0 { 60.0 } else { 200.0 };
        let shot = Shot {
            disc: (middle, size, grey),
            ball: (place, radius, grey + contrast),
            smear,
        };
        let on = seed % 2 == 0;
        let away = if on {
            within(0.0, 0.9) * radius
        } else {
            radius + within(0.5, 4.0)
        };
        // Beside its path when it is meant to miss.
        let way = if on { within(0.0, 6.28) } else { turn + 1.5708 };
        let click = place + Point::new(away, 0.0).rotated(way);
        let answer = match Object::outlined(&shot.paint(2.0, seed), click) {
            Guess::Clear(o) => {
                let what = if o.centre.distance(place) < 0.5 * radius + 0.3 * smear.length()
                    && o.radius < 1.3 * radius + 0.6 * smear.length()
                {
                    "BALL"
                } else {
                    "DISC"
                };
                format!("{what}|{:.2}", o.centre.distance(click))
            }
            Guess::Far(_) => "far|0".into(),
            Guess::Unclear(all) => format!("ask{}|0", all.len()),
            Guess::Nothing => "nothing|0".into(),
        };
        println!(
            "RISK|{seed}|{}|{size:.1}|{radius:.1}|{:.1}|{contrast:.0}|{answer}",
            if on { "on" } else { "off" },
            smear.length()
        );
    }
}

#[test]
fn near() {
    let path = std::env::temp_dir().join("near.mp4");
    demo::write(&path).unwrap();
    let video = Video::open(&path).unwrap();
    let eighth = |n: u32| Point::new(1.0, 0.0).rotated(0.785_398 * f64::from(n));
    let four = [(1.0, 0.0), (-1.0, 0.5), (0.5, 1.0), (0.0, -1.0)];
    let places: [(&str, Vec<Point>); 3] = [
        ("the middle", vec![Point::default()]),
        (
            "the four places",
            four.map(|(x, y)| Point::new(x, y)).to_vec(),
        ),
        ("eight ways 1 px off", (0..8).map(eighth).collect()),
    ];
    // Asked, right, wrong, nothing, and frames in which any asked.
    let mut counts = [[0; 5]; 3];
    for (k, frame) in video.frames(0, Picture::Yuv).unwrap().enumerate() {
        let image = frame.unwrap().into_yuv().unwrap();
        let ball = demo::pixel(demo::time(k));
        for ((_, places), count) in places.iter().zip(&mut counts) {
            let before = count[0];
            for away in places {
                let n = match Object::guess(&image, ball + *away) {
                    Guess::Clear(o) if o.centre.distance(ball) < 0.5 => 1,
                    Guess::Clear(_) => 2,
                    Guess::Nothing => 3,
                    _ => 0,
                };
                count[n] += 1;
            }
            count[4] += usize::from(count[0] > before);
        }
    }
    for ((name, _), [asked, right, wrong, nothing, frames]) in places.iter().zip(counts) {
        println!(
            "NEAR {name}: asked {asked}, right {right}, wrong {wrong}, nothing {nothing}, frames that asked {frames}"
        );
    }
}

#[test]
fn drawn() {
    for grey in [170.0, 160.0] {
        for seed in 1..=4 {
            let still = Point::new(240.4, 170.7);
            let shot = |k: f64| Shot {
                disc: (still, 17.0, 200.0),
                ball: (still + Point::new(22.0 * k, 0.0), 8.0, grey),
                smear: Point::new(20.0, 0.0),
            };
            let first = shot(0.0).paint(2.0, seed);
            let answer = Object::guess(&first, still);
            let circle = Circle::Drawn {
                centre: still,
                radius: 8.0,
            };
            let (mut follower, mark) = Follower::start_on(&first, 0.0, circle, 0).unwrap();
            let mut said = vec![format!("first {:.1} off", mark.pixel.distance(still))];
            for k in 1..8 {
                let k = f64::from(k);
                let at = still + Point::new(22.0 * k, 0.0);
                said.push(
                    match follower.step(shot(k).paint(2.0, seed + 10), k / 30.0) {
                        Ok(mark) => format!("{:.1}", mark.pixel.distance(at)),
                        Err(why) => format!("{why:?}"),
                    },
                );
            }
            println!("DRAWN grey {grey} seed {seed}: click {answer:?}; drawn {said:?}");
        }
    }
}
