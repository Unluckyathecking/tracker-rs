//! What another limit would cost, on scenes made at random. Only to be read.

use tracker_core::demo;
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

/// What the disc and the ball are like.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Clear grey discs.
    Usual,
    /// Grey discs with an edge of 12 to 24 levels.
    Faint,
    /// Clear in brightness, faint in the first colour plane, where alone the ball differs.
    Colour,
}

/// Brightness as drawn, and the first colour plane with half the detail.
fn coloured(shot: &Shot, colours: [f64; 3], grey: f64, seed: u64) -> Yuv {
    let alone = Shot {
        ball: (shot.ball.0, shot.ball.1, grey),
        ..*shot
    };
    let mut image = alone.paint(2.0, seed);
    let mut random = Noise::new(seed + 7);
    let half = (WIDTH / 2, HEIGHT / 2);
    for j in 0..half.1 {
        for i in 0..half.0 {
            let mut sum = 0.0;
            for k in 0..240 {
                let inside = |n: usize| (n as f64 + 0.5) / 2.0;
                let p = Point::new(
                    2.0 * i as f64 + inside(k % 4),
                    2.0 * j as f64 + inside(k / 4 % 4),
                );
                let part = ((k / 16) as f64 + 0.5) / 15.0 - 0.5;
                sum += if p.distance(shot.ball.0 + shot.smear * part) < shot.ball.1 {
                    colours[2]
                } else if p.distance(shot.disc.0) < shot.disc.1 {
                    colours[1]
                } else {
                    colours[0]
                };
            }
            let value = sum / 240.0 + random.gaussian();
            image.data[WIDTH * HEIGHT + j * half.0 + i] = value.round().clamp(0.0, 255.0) as u8;
        }
    }
    image
}

fn scenes(kind: Kind, seeds: u64, offset: u64) {
    for seed in 0..seeds {
        let mut random = Noise::new(offset + seed);
        let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
        let middle = Point::new(within(200.0, 280.0), within(150.0, 210.0));
        let size = 16.0 * within(0.0, 1.95).exp();
        let radius = within(4.0, 12.0f64.min(0.5 * size));
        let turn = within(0.0, 6.28);
        let smear = Point::new(within(-10.0, 25.0).max(0.0), 0.0).rotated(turn);
        let place = middle + Point::new(within(0.0, 0.7) * size, 0.0).rotated(within(0.0, 6.28));
        let strongest = if kind == Kind::Colour { 60.0 } else { 110.0 };
        let contrast = within(12.0, strongest) * if within(0.0, 1.0) < 0.5 { 1.0 } else { -1.0 };
        let grey = if contrast > 0.0 { 60.0 } else { 200.0 };
        let mut shot = Shot {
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
        let image = if kind == Kind::Usual {
            shot.paint(2.0, seed)
        } else {
            let edge = within(12.0, 24.0) * if within(0.0, 1.0) < 0.5 { 1.0 } else { -1.0 };
            if kind == Kind::Faint {
                (shot.disc.2, shot.ball.2) = (100.0 + edge, 100.0 + edge + contrast);
                shot.paint(2.0, seed)
            } else {
                let colours = [128.0, 128.0 + edge, 128.0 + edge + contrast];
                coloured(&shot, colours, grey, seed)
            }
        };
        let what = |o: &Object| {
            let is_ball = o.centre.distance(place) < 0.5 * radius + 0.3 * smear.length()
                && o.radius < 1.3 * radius + 0.6 * smear.length();
            if is_ball { "BALL" } else { "DISC" }
        };
        let answer = match Object::guess(&image, click) {
            Guess::Clear(o) => format!("clear|{}", what(&o)),
            Guess::Far(o) => format!("far|{}", what(&o)),
            Guess::Unclear(all) => {
                let all: Vec<_> = all.iter().map(what).collect();
                format!("ask|{}", all.join(","))
            }
            Guess::Nothing => "nothing|".into(),
        };
        println!(
            "RISK|{kind:?}|{seed}|{}|{size:.1}|{radius:.1}|{:.1}|{contrast:.0}|{answer}",
            if on { "on" } else { "off" },
            smear.length()
        );
    }
}

#[test]
fn risk() {
    scenes(Kind::Usual, 1600, 50_000);
}

#[test]
fn risk_faint() {
    scenes(Kind::Faint, 800, 100_000);
}

#[test]
fn risk_colour() {
    scenes(Kind::Colour, 800, 200_000);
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
