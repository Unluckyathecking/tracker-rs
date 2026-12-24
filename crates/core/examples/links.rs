//! Where tracking puts an object in each frame, beside where it is.
//!
//!     links made [more]                         follow made-up clips
//!     links follow VIDEO FRAME X Y RADIUS END   follow an object in a clip
//!
//! Prints rows for `measure/links.py`: case, clip, frame, x, y, true x, true y, and the
//! stated uncertainties of x and y. A clip whose truth is not known has nothing under it.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use tracker_core::follow::{Run, Target};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Noise, Pose, Scene};
use tracker_core::video::Video;

const WIDTH: usize = 640;
const HEIGHT: usize = 480;
const REPEATS: usize = 16;

/// How ffmpeg writes a clip. Phones put a whole picture in each second and never look
/// ahead. What a chat program or a website sends on does look ahead, and is rougher.
const EXACT: &str = "-c:v libx264 -preset ultrafast -qp 0";
const PHONE: &str = "-c:v libx264 -preset fast -crf 21 -bf 0 -g {rate}";
const LOW: &str = "-c:v libx264 -preset medium -crf 32";
const HEVC: &str = "-c:v libx265 -preset fast -crf 24 -bf 0 -g {rate} -x265-params log-level=none";

#[derive(Clone, Copy)]
struct Case {
    codec: (&'static str, &'static str),
    texture: f64,
    radius: f64,
    /// Pixels a frame, sideways.
    speed: f64,
    rate: usize,
    /// Camera noise in grey levels.
    noise: f64,
    /// Radians a frame.
    spin: f64,
    /// Whether the ball has a mark on it that shows how it is turned.
    marked: bool,
    /// How long the shutter is open, as a share of a frame.
    shutter: f64,
    /// Click up to a pixel out, and let the tracker judge the size.
    rough_click: bool,
    /// How far from the middle the click is, in pixels, in a direction drawn for each clip.
    click_off: f64,
}

const BASE: Case = Case {
    codec: ("phone", PHONE),
    texture: 12.0,
    radius: 12.0,
    speed: 3.0,
    rate: 30,
    noise: 2.0,
    spin: 0.05,
    marked: true,
    shutter: 0.0,
    rough_click: false,
    click_off: 0.0,
};

impl Case {
    fn name(&self) -> String {
        format!(
            "{} texture={} radius={} speed={} rate={} noise={} spin={} shutter={} click={}{}",
            self.codec.0,
            self.texture,
            self.radius,
            self.speed,
            self.rate,
            self.noise,
            self.spin,
            self.shutter,
            if self.rough_click {
                "rough".to_string()
            } else if self.click_off > 0.0 {
                format!("{}px", self.click_off)
            } else {
                "exact".to_string()
            },
            if self.marked { "" } else { " plain ball" },
        )
    }

    /// Thrown up from the left, and back down to the same height at the end.
    fn poses(&self, rng: &mut Noise) -> Vec<Pose> {
        let room = WIDTH as f64 - 100.0;
        let count = ((room / self.speed) as usize).min(120);
        let start = Point::new(40.0 + 20.0 * rng.uniform(), 400.0 + 20.0 * rng.uniform());
        // As fast upwards at first as twice sideways, if the picture has room.
        let last = (count - 1) as f64;
        let rise = (2.0 * self.speed * last / 4.0).min(330.0);
        let speed = self.speed * (0.9 + 0.1 * rng.uniform());
        let turn = std::f64::consts::TAU * rng.uniform();
        (0..count)
            .map(|k| {
                let k = k as f64;
                let s = k / last;
                Pose {
                    centre: start + Point::new(speed * k, -4.0 * rise * s * (1.0 - s)),
                    angle: turn + self.spin * k,
                }
            })
            .collect()
    }

    fn pictures(&self, poses: &[Pose], seed: u64) -> Vec<Yuv> {
        let usual = Scene::default();
        let scene = Scene {
            marking: if self.marked {
                usual.marking
            } else {
                usual.ball
            },
            width: WIDTH,
            height: HEIGHT,
            radius: self.radius,
            texture: self.texture,
            noise: self.noise,
            ..usual
        };
        let seeds = |k: usize| seed * 1000 + k as u64;
        let blurred = |k: usize| {
            const STEPS: usize = 8;
            let other = if k == 0 { poses[1] } else { poses[k - 1] };
            let way = if k == 0 { -1.0 } else { 1.0 };
            let step = (poses[k].centre - other.centre) * (way * self.shutter);
            // Even about the middle of the time the shutter is open.
            let at = |i: usize| (i as f64 + 0.5) / STEPS as f64 - 0.5;
            let during: Vec<Pose> = (0..STEPS)
                .map(|i| Pose {
                    centre: poses[k].centre + step * at(i),
                    angle: poses[k].angle + self.spin * self.shutter * at(i),
                })
                .collect();
            scene.render_blurred(&during, seeds(k))
        };
        let sharp = |k: usize| scene.render(poses[k], seeds(k));
        (0..poses.len())
            .map(|k| {
                if self.shutter > 0.0 {
                    blurred(k)
                } else {
                    sharp(k)
                }
            })
            .collect()
    }

    fn rows(&self, repeat: usize, file: &Path) -> String {
        let seed = 7 + repeat as u64;
        let mut rng = Noise::new(seed);
        let poses = self.poses(&mut rng);
        let codec = self.codec.1.replace("{rate}", &self.rate.to_string());
        write(file, self.rate, &codec, &self.pictures(&poses, seed));
        let mut target = Target {
            at: poses[0].centre,
            radius: Some(self.radius),
        };
        if self.rough_click {
            target.at = target.at + Point::new(rng.uniform() - 0.5, rng.uniform() - 0.5) * 2.0;
            target.radius = None;
        }
        if self.click_off > 0.0 {
            let way = std::f64::consts::TAU * rng.uniform();
            target.at = target.at + Point::new(way.cos(), way.sin()) * self.click_off;
        }
        let name = self.name();
        let video = Video::open(file).expect("a clip just written opens");
        assert_eq!(video.frame_count(), poses.len(), "{name}");
        let truth = |frame: usize| Some(poses[frame].centre);
        rows(&name, repeat, &video, 0, usize::MAX, target, truth)
    }
}

fn write(file: &Path, rate: usize, codec: &str, pictures: &[Yuv]) {
    let mut child = Command::new("ffmpeg")
        .args([
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "yuv420p",
        ])
        .args(["-s", &format!("{WIDTH}x{HEIGHT}"), "-r", &rate.to_string()])
        .args(["-i", "pipe:0", "-pix_fmt", "yuv420p", "-threads", "1"])
        .args(codec.split(' '))
        .arg(file)
        .stdin(Stdio::piped())
        .spawn()
        .expect("ffmpeg starts");
    let mut stdin = child.stdin.take().expect("it was asked for");
    for picture in pictures {
        stdin
            .write_all(&picture.data)
            .expect("ffmpeg takes pictures");
    }
    drop(stdin);
    assert!(child.wait().expect("ffmpeg ends").success(), "{codec}");
}

/// A line for each frame where the object was found.
fn rows(
    case: &str,
    clip: usize,
    video: &Video,
    start: usize,
    end: usize,
    target: Target,
    truth: impl Fn(usize) -> Option<Point>,
) -> String {
    let mut lines = String::new();
    for step in Run::start(video, start, end, target, 0).expect("there is something to follow") {
        let step = step.expect("the clip decodes");
        let Ok(mark) = step.found else {
            continue;
        };
        let p = mark.pixel;
        let truth = truth(step.frame).map_or(",".into(), |t| format!("{:.5},{:.5}", t.x, t.y));
        let (a, b) = (mark.cov.xx.sqrt(), mark.cov.yy.sqrt());
        lines += &format!(
            "{case},{clip},{},{:.5},{:.5},{truth},{a:.5},{b:.5}\n",
            step.frame, p.x, p.y
        );
    }
    lines
}

fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for codec in [
        ("exact", EXACT),
        ("phone", PHONE),
        ("low", LOW),
        ("hevc", HEVC),
    ] {
        for texture in [0.0, 12.0] {
            for radius in [6.0, 12.0, 24.0] {
                for speed in [0.5, 3.0, 12.0] {
                    cases.push(Case {
                        codec,
                        texture,
                        radius,
                        speed,
                        ..BASE
                    });
                }
            }
        }
    }
    // One thing changed at a time.
    for codec in [("phone", PHONE), ("low", LOW)] {
        let base = Case { codec, ..BASE };
        cases.extend([
            Case { rate: 60, ..base },
            Case { rate: 240, ..base },
            Case { noise: 0.0, ..base },
            Case { noise: 6.0, ..base },
            Case { spin: 0.0, ..base },
            Case { spin: 0.3, ..base },
            Case {
                shutter: 0.5,
                ..base
            },
            Case {
                rough_click: true,
                ..base
            },
        ]);
    }
    cases
}

/// Balls that do not turn, or turn at another speed, or do not show it.
fn more_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for codec in [("phone", PHONE), ("low", LOW)] {
        for texture in [0.0, 12.0] {
            for radius in [6.0, 12.0, 24.0] {
                for speed in [0.5, 3.0, 12.0] {
                    cases.push(Case {
                        codec,
                        texture,
                        radius,
                        speed,
                        spin: 0.0,
                        ..BASE
                    });
                }
            }
        }
        for speed in [0.5, 3.0] {
            let base = Case {
                codec,
                speed,
                ..BASE
            };
            cases.extend([0.01, 0.02, 0.1].map(|spin| Case { spin, ..base }));
            cases.push(Case {
                spin: 0.0,
                marked: false,
                ..base
            });
            cases.push(Case {
                spin: 0.0,
                rough_click: true,
                ..base
            });
        }
    }
    cases
}

/// Balls without marks on them, which most real ones are.
fn plain_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for codec in [
        ("exact", EXACT),
        ("phone", PHONE),
        ("low", LOW),
        ("hevc", HEVC),
    ] {
        for texture in [0.0, 12.0] {
            for radius in [6.0, 12.0, 24.0] {
                for speed in [0.5, 3.0, 12.0] {
                    cases.push(Case {
                        codec,
                        texture,
                        radius,
                        speed,
                        spin: 0.0,
                        marked: false,
                        ..BASE
                    });
                }
            }
        }
    }
    cases
}

/// Clicks further and further from the middle of the ball.
fn click_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for codec in [("exact", EXACT), ("phone", PHONE)] {
        for radius in [12.0, 24.0] {
            for click_off in [0.0, 0.1, 0.3, 1.0] {
                let base = Case {
                    codec,
                    radius,
                    click_off,
                    ..BASE
                };
                cases.push(base);
                cases.push(Case {
                    spin: 0.0,
                    marked: false,
                    ..base
                });
            }
        }
    }
    cases
}

/// Every clip, over all the processors, printed in order.
fn made(cases: &[Case]) {
    let total = cases.len() * REPEATS;
    let next = AtomicUsize::new(0);
    let done = Mutex::new(vec![String::new(); total]);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for thread in 0..threads {
            let (next, done) = (&next, &done);
            scope.spawn(move || {
                let file = std::env::temp_dir().join(format!("links-{thread}.mp4"));
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    if k >= total {
                        return;
                    }
                    let rows = cases[k / REPEATS].rows(k % REPEATS, &file);
                    done.lock().expect("no thread panicked")[k] = rows;
                }
            });
        }
    });
    for rows in done.into_inner().expect("no thread panicked") {
        print!("{rows}");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["made"] => made(&cases()),
        ["made", "more"] => made(&more_cases()),
        ["made", "clicks"] => made(&click_cases()),
        ["made", "plain"] => made(&plain_cases()),
        ["follow", file, frame, x, y, radius, end] => {
            let number = |text: &str| text.parse::<f64>().expect("a number");
            let target = Target {
                at: Point::new(number(x), number(y)),
                radius: Some(number(radius)),
            };
            let path = PathBuf::from(file);
            let video = Video::open(&path).expect("the clip opens");
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            let name = name.replace(',', " ");
            let (start, end) = (number(frame) as usize, number(end) as usize);
            print!("{}", rows(&name, 0, &video, start, end, target, |_| None));
        }
        _ => panic!("links made [more], or links follow VIDEO FRAME X Y RADIUS END"),
    }
}
