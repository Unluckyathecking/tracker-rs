//! What the sample clip shows: a ball thrown past a wall, beside a metre rule.

use std::ops::Range;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Colour, Pose, Scene};

/// The ends of the metre rule in the picture.
pub const RULE: (Point, Point) = (Point::new(31.0, 430.0), Point::new(31.0, 170.0));

const RULE_ACROSS: Range<usize> = 18..44;
const RULE_DOWN: Range<usize> = 170..430;
/// It stands on the floor.
const FLOOR: usize = 430;

const WALL: Colour = [200.0, 121.0, 132.0];
/// Not much darker than the wall, or the line between them would be the clearest
/// edge near the ball.
const BOARDS: Colour = [172.0, 116.0, 138.0];
const WOOD: Colour = [205.0, 80.0, 150.0];
const INK: Colour = [45.0, 128.0, 128.0];
const BALL: Colour = [105.0, 91.0, 196.0];

/// "1 m", as it is written on the rule. Each sign is a square of this many pixels.
const LETTERS: [&str; 7] = [
    ".#........",
    "##........",
    ".#...##.#.",
    ".#...#.#.#",
    ".#...#.#.#",
    ".#...#.#.#",
    "###..#.#.#",
];
const LETTER_PIXELS: usize = 2;
/// Where they start on the rule.
const LETTERS_AT: (usize, usize) = (3, 123);

pub fn picture(pose: Pose, seed: u64) -> Yuv {
    let scene = Scene {
        ball: BALL,
        // Plain, so that a click on it can only mean the whole ball.
        marking: BALL,
        background: WALL,
        texture: 0.0,
        noise: 2.0,
        ..Scene::default()
    };
    let mut image = scene.render(pose, seed);
    let mut start = 0;
    for (plane, size) in [(0, 1), (1, 2), (2, 2)] {
        let (width, height) = (image.width.div_ceil(size), image.height.div_ceil(size));
        for (k, value) in image.data[start..start + width * height]
            .iter_mut()
            .enumerate()
        {
            let colour = behind(k % width * size, k / width * size);
            // Added, so that the camera noise is the same everywhere.
            let seen = f64::from(*value) + colour[plane] - WALL[plane];
            *value = seen.clamp(0.0, 255.0) as u8;
        }
        start += width * height;
    }
    image
}

/// The colour of a pixel that the ball does not cover.
fn behind(x: usize, y: usize) -> Colour {
    if RULE_ACROSS.contains(&x) && RULE_DOWN.contains(&y) {
        return on_rule(x - RULE_ACROSS.start, y - RULE_DOWN.start);
    }
    if y < FLOOR { WALL } else { BOARDS }
}

fn on_rule(x: usize, y: usize) -> Colour {
    let (width, height) = (RULE_ACROSS.len(), RULE_DOWN.len());
    let at_end = y < 4 || y >= height - 4;
    let at_side = x < 2 || x >= width - 2;
    if at_end || at_side || is_letter(x, y) || is_tick(x, y, height) {
        INK
    } else {
        WOOD
    }
}

/// A long line every 10 cm and a short one half way, but none through the letters.
fn is_tick(x: usize, y: usize, height: usize) -> bool {
    let near = |part: usize| (y + 1) % (height / part) < 2;
    let beside_letters = (LETTERS_AT.1 - 4..LETTERS_AT.1 + 18).contains(&y);
    !beside_letters && ((near(10) && x < 11) || (near(20) && x < 7))
}

fn is_letter(x: usize, y: usize) -> bool {
    let (left, top) = LETTERS_AT;
    let (Some(x), Some(y)) = (x.checked_sub(left), y.checked_sub(top)) else {
        return false;
    };
    let row = LETTERS.get(y / LETTER_PIXELS);
    row.and_then(|row| row.as_bytes().get(x / LETTER_PIXELS)) == Some(&b'#')
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracker_core::demo;
    use tracker_core::track::{Guess, Object};

    fn frame(n: usize) -> (Pose, Yuv) {
        let pose = demo::pose(n);
        (pose, picture(pose, n as u64))
    }

    #[test]
    fn the_rule_is_one_metre_long() {
        let (a, b) = (0.1, 0.4);
        let pixels = demo::pixel(a).distance(demo::pixel(b));
        let metres = demo::place(a).distance(demo::place(b));
        assert!((RULE.0.distance(RULE.1) / (pixels / metres) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn its_ends_are_easy_to_see() {
        let (_, image) = frame(30);
        let light = |y: usize| f64::from(image.data[y * image.width + 31]);
        // The last row of the rule and the first beyond it, at each end.
        assert!(light(169) - light(170) > 100.0);
        assert!(light(434) - light(429) > 50.0);
        assert!(light(175) - light(172) > 100.0 && light(425) - light(428) > 100.0);
    }

    #[test]
    fn the_ball_never_hides_the_rule_or_touches_the_floor() {
        for n in 0..demo::FRAMES {
            let (at, reach) = (demo::pose(n).centre, Scene::default().radius + 4.0);
            assert!(at.x - reach > RULE_ACROSS.end as f64, "{n}");
            assert!(at.y + reach < FLOOR as f64 && at.y > reach, "{n}");
        }
    }

    #[test]
    fn a_click_anywhere_on_the_ball_finds_it() {
        let real = Scene::default().radius;
        let mut wrong = Vec::new();
        for n in [0, 5, 30, demo::FRAMES - 1] {
            let (Pose { centre, .. }, image) = frame(n);
            for (i, j) in (-3i32..=3).flat_map(|j| (-3i32..=3).map(move |i| (i, j))) {
                let off = Point::new(f64::from(i), f64::from(j)) * 3.0;
                if off.length() > 0.8 * real {
                    continue;
                }
                // The ball, if its marking is offered too.
                let larger = |a: &Object, b: &Object| a.radius.total_cmp(&b.radius);
                let found = match Object::outlined(&image, centre + off) {
                    Guess::Clear(found) => found,
                    Guess::Unclear(offered) => offered.into_iter().max_by(larger).unwrap(),
                    other => panic!("{n}, {off:?}: {other:?}"),
                };
                let far = found.centre.distance(centre);
                if far > 1.0 || (found.radius / real - 1.0).abs() > 0.15 {
                    wrong.push((n, off, found));
                }
            }
        }
        assert!(wrong.is_empty(), "{}: {wrong:#?}", wrong.len());
    }

    #[test]
    fn the_ball_stands_out_from_the_wall() {
        let (Pose { centre, .. }, image) = frame(30);
        let light = |x: f64, y: f64| f64::from(image.data[y as usize * image.width + x as usize]);
        let wall = light(600.0, 100.0);
        // The same all over.
        for turn in 0..12 {
            let part = Point::new(9.0, 0.0).rotated(f64::from(turn) * 0.5);
            let ball = light(centre.x + part.x, centre.y + part.y);
            assert!(wall - ball > 60.0, "{ball} on {wall}");
        }
    }

    fn sum(data: &[u8]) -> u64 {
        use std::hash::{DefaultHasher, Hasher};
        let mut hasher = DefaultHasher::new();
        hasher.write(data);
        hasher.finish()
    }

    fn least(room: [f64; 3]) -> f64 {
        room.into_iter().fold(f64::INFINITY, f64::min)
    }

    /// Prints only.
    #[test]
    fn what_a_click_on_the_sample_means() {
        use tracker_core::video::{Picture, Stop, Video};
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("sample.mp4");
        demo::film(&path, picture, &Stop::default()).unwrap();
        let video = Video::open(&path).unwrap();
        let (mut sums, mut rooms, mut refused) = (Vec::new(), Vec::new(), Vec::new());
        // Clear, unclear, far, nothing, and clear with less than one grey level to spare.
        let mut near = [0; 5];
        let mut near_rooms = Vec::new();
        for one in video.frames(0, Picture::Yuv).unwrap() {
            let one = one.unwrap();
            let (n, at) = (one.index, demo::pixel(one.time));
            let image = one.into_yuv().unwrap();
            sums.extend(sum(&image.data).to_le_bytes());
            let guess = Object::guess(&image, at);
            let room = Object::room(&image, at);
            let [y, u, v] = room;
            println!("ROOM {n:2} brightness {y:.1} colour {u:.1} {v:.1}");
            if matches!(guess, Guess::Clear(_)) {
                rooms.push(least(room));
            } else {
                refused.push(n);
                println!("WHY {n} click {at:?}: {guess:?}");
            }
            if std::env::var_os("NEAR").is_none() {
                continue;
            }
            for (i, j) in (-2i32..=2).flat_map(|j| (-2i32..=2).map(move |i| (i, j))) {
                let click = at + Point::new(f64::from(i), f64::from(j)) * 2.0;
                match Object::guess(&image, click) {
                    Guess::Clear(_) => {
                        near[0] += 1;
                        let room = least(Object::room(&image, click));
                        near[4] += usize::from(room < 1.0);
                        near_rooms.push(room);
                    }
                    Guess::Unclear(_) => near[1] += 1,
                    Guess::Far(_) => near[2] += 1,
                    Guess::Nothing => near[3] += 1,
                }
            }
        }
        rooms.sort_by(f64::total_cmp);
        near_rooms.sort_by(f64::total_cmp);
        println!(
            "MIDDLE pictures {:016x}: refused {} {refused:?}, accepted {} with room least {:.2} middle {:.2}, under one level {}",
            sum(&sums),
            refused.len(),
            rooms.len(),
            rooms[0],
            rooms[rooms.len() / 2],
            rooms.iter().filter(|r| **r < 1.0).count()
        );
        if let Some(first) = near_rooms.first() {
            println!(
                "NEAR clear, unclear, far, nothing, clear with room under one level {near:?}, least room {first:.2}"
            );
        }
    }
}
