//! What a click is taken to mean, on scenes drawn from their geometry.

use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Noise, Pose, Scene};
use tracker_core::track::{Guess, Object};

const WIDTH: usize = 480;
const HEIGHT: usize = 360;

/// Something painted over what is behind it: its grey level, where it is.
type Layer = Box<dyn Fn(Point) -> Option<f64>>;

fn disc(centre: Point, radius: f64, grey: f64) -> Layer {
    Box::new(move |p| (p.distance(centre) < radius).then_some(grey))
}

/// A rectangle turned about its middle.
fn slab(centre: Point, half: (f64, f64), angle: f64, grey: f64) -> Layer {
    let (sin, cos) = angle.sin_cos();
    Box::new(move |p| {
        let away = p - centre;
        let along = away.x * cos + away.y * sin;
        let across = away.y * cos - away.x * sin;
        (along.abs() < half.0 && across.abs() < half.1).then_some(grey)
    })
}

/// Checks like those of a tablecloth.
fn checks(side: f64, light: f64, dark: f64) -> Layer {
    Box::new(move |p| {
        let odd = ((p.x / side).floor() + (p.y / side).floor()).rem_euclid(2.0) > 0.5;
        Some(if odd { dark } else { light })
    })
}

/// Paint the layers in order, sampled 3 by 3 inside each pixel.
fn paint(layers: &[Layer], noise: f64, seed: u64) -> Yuv {
    paint_moving(&[layers], noise, seed)
}

/// As [`paint`], averaged over what there is to see while the shutter is open.
fn paint_moving(moments: &[&[Layer]], noise: f64, seed: u64) -> Yuv {
    const SUB: usize = 3;
    let mut random = Noise::new(seed);
    let mut data = Vec::with_capacity(Yuv::byte_len(WIDTH, HEIGHT));
    for j in 0..HEIGHT {
        for i in 0..WIDTH {
            let sum: f64 = (0..SUB * SUB)
                .map(|k| {
                    let inside = |n: usize| (n as f64 + 0.5) / SUB as f64;
                    let p = Point::new(i as f64 + inside(k % SUB), j as f64 + inside(k / SUB));
                    let grey =
                        |layers: &&[Layer]| layers.iter().rev().find_map(|l| l(p)).unwrap_or(100.0);
                    moments.iter().map(grey).sum::<f64>() / moments.len() as f64
                })
                .sum();
            let grey = sum / (SUB * SUB) as f64 + noise * random.gaussian();
            data.push(grey.round().clamp(0.0, 255.0) as u8);
        }
    }
    data.resize(Yuv::byte_len(WIDTH, HEIGHT), 128);
    Yuv::new(WIDTH, HEIGHT, data).unwrap()
}

/// Within a quarter of its radius.
fn is(found: &Object, centre: Point, radius: f64) -> bool {
    found.centre.distance(centre) < 0.25 * radius && (found.radius / radius - 1.0).abs() < 0.25
}

const BALL: Point = Point { x: 240.4, y: 170.7 };

fn guess(layers: Vec<Layer>, away: Point) -> Guess {
    Object::guess(&paint(&layers, 2.0, 5), BALL + away)
}

fn assert_clear(name: &str, layers: Vec<Layer>, radius: f64) {
    let found = guess(layers, Point::new(-0.3, 0.2) * radius);
    let Guess::Clear(object) = &found else {
        panic!("{name}: {found:?}");
    };
    assert!(is(object, BALL, radius), "{name}: {found:?}");
}

#[test]
fn strong_lines_behind_a_ball_are_passed_over() {
    let ball = || disc(BALL, 18.0, 190.0);
    let far = Point::new(240.0, 225.0);
    let rail = || slab(far, (400.0, 12.0), 0.05, 250.0);
    let tape = slab(Point::new(290.0, 170.0), (9.0, 400.0), 0.0, 10.0);
    assert_clear("rail", vec![rail(), ball()], 18.0);
    assert_clear("rail and tape", vec![rail(), tape, ball()], 18.0);
}

#[test]
fn a_string_or_a_finger_over_the_rim_does_no_harm() {
    let ball = |radius| disc(BALL, radius, 30.0);
    let string = slab(Point::new(240.0, 80.0), (1.5, 80.0), 0.0, 40.0);
    assert_clear("bob", vec![string, ball(16.0)], 16.0);
    let finger = slab(BALL + Point::new(42.0, 6.0), (24.0, 7.0), 0.1, 160.0);
    assert_clear("held", vec![ball(26.0), finger], 26.0);
}

#[test]
fn a_glint_is_not_an_object() {
    let glint = disc(BALL + Point::new(5.0, -6.0), 3.0, 230.0);
    assert_clear("glint", vec![disc(BALL, 20.0, 40.0), glint], 20.0);
}

/// A click often lands on the glint itself.
#[test]
fn a_click_on_a_glint_offers_the_ball() {
    let at = Point::new(5.0, -6.0);
    for radius in [2.0, 3.0, 4.5, 8.0] {
        let layers = vec![disc(BALL, 20.0, 40.0), disc(BALL + at, radius, 230.0)];
        let found = guess(layers, at);
        let offered = match &found {
            Guess::Clear(one) => is(one, BALL, 20.0),
            Guess::Unclear(choices) => choices.iter().any(|o| is(o, BALL, 20.0)),
            Guess::Nothing => false,
        };
        assert!(offered, "{radius}: {found:?}");
    }
}

/// It is too small to be measured, and it looks just like a sticker. Nothing in one
/// picture tells them apart.
#[test]
fn a_tiny_ball_before_a_clock_is_never_taken_for_the_clock() {
    for clock in [10.0, 12.0, 14.0, 16.0, 18.0, 20.0, 25.0, 40.0, 80.0, 110.0] {
        for radius in [3.0, 4.0, 5.0] {
            for (out, grey) in [(0.0, 40.0), (0.5, 40.0), (0.8, 40.0), (0.3, 185.0)] {
                let face = disc(BALL + Point::new(out * clock, 0.0), clock, 220.0);
                let layers = vec![face, disc(BALL, radius, grey)];
                let found = guess(layers, Point::new(0.5, -0.5));
                let clear = match &found {
                    Guess::Clear(object) => object.radius < 1.5 * radius,
                    _ => true,
                };
                assert!(clear, "{radius} before {clock}: {found:?}");
            }
        }
    }
}

#[test]
fn a_ball_before_a_board_as_clear_as_itself_is_a_question() {
    let board = disc(BALL + Point::new(15.0, -10.0), 90.0, 170.0);
    let found = guess(vec![board, disc(BALL, 18.0, 250.0)], Point::new(4.0, -5.0));
    let Guess::Unclear(choices) = &found else {
        panic!("{found:?}");
    };
    assert!(choices.iter().any(|o| is(o, BALL, 18.0)), "{found:?}");
    assert!(choices.iter().any(|o| o.radius > 80.0), "{found:?}");
}

/// The board is by far the clearest thing, but the click was on the ball.
#[test]
fn a_faint_ball_before_a_clear_board_is_a_question() {
    let board = disc(BALL + Point::new(15.0, -10.0), 90.0, 220.0);
    let found = guess(vec![board, disc(BALL, 18.0, 190.0)], Point::new(4.0, -5.0));
    let Guess::Unclear(choices) = &found else {
        panic!("{found:?}");
    };
    assert!(choices.iter().any(|o| is(o, BALL, 18.0)), "{found:?}");
}

/// Blur leaves the ball without an outline, so the board has the only one there is.
fn blurred_ball_before_a_board(name: &str, board: (Point, f64), radius: f64, smear: Point) {
    let moments: Vec<[Layer; 3]> = (0..15)
        .map(|k| {
            let along = smear * ((f64::from(k) + 0.5) / 15.0 - 0.5);
            [
                slab(BALL, (999.0, 999.0), 0.0, 90.0),
                disc(BALL + board.0, board.1, 200.0),
                disc(BALL + along, radius, 150.0),
            ]
        })
        .collect();
    let moments: Vec<&[Layer]> = moments.iter().map(|m| &m[..]).collect();
    for noise in [1.0, 2.0, 4.0] {
        let found = Object::guess(&paint_moving(&moments, noise, 5), BALL);
        assert!(
            !matches!(found, Guess::Clear(_)),
            "{name}, {noise}: {found:?}"
        );
    }
}

#[test]
fn a_blurred_ball_before_a_clear_board_is_not_the_board() {
    let level = |smear: f64| Point::new(smear, 0.0);
    let middle = (Point::new(15.0, -10.0), 90.0);
    blurred_ball_before_a_board("in the middle", middle, 10.0, level(30.0));
    let rim = (Point::new(-60.0, 48.0), 100.0);
    blurred_ball_before_a_board("near the rim", rim, 9.0, level(14.0));
    let small = (Point::default(), 55.0);
    blurred_ball_before_a_board("past both rims", small, 18.0, level(72.0));
}

/// The other way about: the ball is by far the clearest thing.
#[test]
fn a_clear_ball_before_a_faint_board_is_a_question() {
    let board = disc(BALL + Point::new(15.0, -10.0), 90.0, 160.0);
    let found = guess(vec![board, disc(BALL, 18.0, 20.0)], Point::new(4.0, -5.0));
    let Guess::Unclear(choices) = &found else {
        panic!("{found:?}");
    };
    assert!(choices.iter().any(|o| is(o, BALL, 18.0)), "{found:?}");
    assert!(choices.iter().any(|o| o.radius > 80.0), "{found:?}");
}

/// No circle fits a square board well, so it is offered from some clicks only. The
/// ball always is.
#[test]
fn a_ball_before_a_faint_square_board_is_found_or_offered() {
    for (x, y) in [(-5.4, 3.6), (4.0, -5.0), (0.0, 0.0), (9.0, 2.0)] {
        let board = slab(BALL + Point::new(20.0, 10.0), (110.0, 100.0), 0.1, 130.0);
        let found = guess(vec![board, disc(BALL, 18.0, 190.0)], Point::new(x, y));
        let choices = match &found {
            Guess::Clear(one) => std::slice::from_ref(one),
            Guess::Unclear(choices) => choices,
            Guess::Nothing => &[],
        };
        assert!(choices.iter().any(|o| is(o, BALL, 18.0)), "{found:?}");
    }
}

/// Part of the ball is in front of the board and part is not.
#[test]
fn a_faint_ball_across_the_edge_of_a_clear_board_is_a_question() {
    for (reach, side) in [(0.0, 0.0), (6.0, 1.0), (-6.0, 2.0), (10.0, 4.0)] {
        let edge = Point::new(90.0 + reach, 0.0).rotated(side);
        let layers = vec![disc(BALL - edge, 90.0, 220.0), disc(BALL, 18.0, 160.0)];
        let found = guess(layers, Point::new(-6.0, 0.0).rotated(side));
        let choices = match &found {
            Guess::Clear(one) => std::slice::from_ref(one),
            Guess::Unclear(choices) => choices,
            Guess::Nothing => continue,
        };
        assert!(
            choices.iter().any(|o| is(o, BALL, 18.0)),
            "{reach}: {found:?}"
        );
    }
}

/// No circle fits it, so any single answer would slide along its sides.
#[test]
fn a_long_block_is_never_given_one_size() {
    for angle in [0.0, 0.35] {
        for (along, half) in [
            (0.0, (60.0, 20.0)),
            (35.0, (60.0, 20.0)),
            (0.0, (45.0, 22.0)),
        ] {
            let block = slab(BALL, half, angle, 15.0);
            let away = Point::new(along, 5.0).rotated(angle);
            let found = guess(vec![checks(23.0, 170.0, 120.0), block], away);
            assert!(!matches!(found, Guess::Clear(_)), "{found:?}");
        }
    }
}

#[test]
fn nothing_is_found_on_a_plain_wall_or_along_a_line() {
    let line = slab(BALL, (400.0, 8.0), 0.4, 220.0);
    for layers in [vec![], vec![line]] {
        assert_eq!(guess(layers, Point::default()), Guess::Nothing);
    }
}

/// A point off the centre of a ball that spins goes round in circles, which looks
/// like a change of speed.
#[test]
fn a_spinning_ball_is_clicked_at_its_centre() {
    let mut random = Noise::new(3);
    for (k, radius) in [10.0, 14.0, 25.0, 42.0]
        .into_iter()
        .cycle()
        .take(40)
        .enumerate()
    {
        let scene = Scene {
            radius,
            noise: 2.0,
            ..Scene::default()
        };
        let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
        let centre = Point::new(within(200.0, 400.0), within(150.0, 300.0));
        let angle = within(0.0, 6.3);
        let away = Point::new(within(0.0, 0.6) * radius, 0.0).rotated(within(0.0, 6.3));
        let image = scene.render(Pose { centre, angle }, k as u64);
        let off = match Object::guess(&image, centre + away) {
            Guess::Clear(object) => object.centre.distance(centre),
            Guess::Unclear(all) => {
                let largest = all.iter().max_by(|a, b| a.radius.total_cmp(&b.radius));
                largest.unwrap().centre.distance(centre)
            }
            Guess::Nothing => panic!("{k}: nothing found"),
        };
        println!("PASSMARK clicked centre, radius {radius}: {off:.2} px off");
        assert!(off < 0.5, "{k}");
    }
}

/// How often each answer is given.
#[derive(Debug, Default)]
struct Tally {
    right: usize,
    asked: usize,
    asked_without_it: usize,
    nothing: usize,
    wrong: usize,
}

/// A ball somewhere among lines and larger shapes, all of random strength. It is
/// at least 25 grey levels from anything it could be in front of. `None` if the rest
/// leaves no such grey.
fn cluttered(seed: u64) -> Option<(Yuv, Point, f64, Point)> {
    let mut random = Noise::new(seed);
    let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
    let radius = 6.0 * within(0.0, 2.0).exp();
    let centre = Point::new(within(120.0, 360.0), within(100.0, 260.0));
    let mut layers: Vec<Layer> = Vec::new();
    let mut greys = vec![100.0];
    let (shapes, lines) = (within(0.0, 3.0) as usize, within(0.0, 5.0) as usize);
    for k in 0..shapes + lines {
        let at = centre + Point::new(within(-90.0, 90.0), within(-90.0, 90.0));
        let half = if k < shapes {
            (within(50.0, 150.0), within(50.0, 150.0))
        } else {
            (500.0, within(1.0, 15.0))
        };
        let grey = within(0.0, 255.0);
        layers.push(slab(at, half, within(0.0, 3.0), grey));
        greys.push(grey);
    }
    let grey = std::iter::repeat_with(|| within(0.0, 255.0))
        .take(1000)
        .find(|g| greys.iter().all(|other| (g - other).abs() > 25.0))?;
    layers.push(disc(centre, radius, grey));
    let click = centre + Point::new(within(0.0, 0.6) * radius, 0.0).rotated(within(0.0, 6.3));
    let noise = within(0.5, 4.0);
    Some((paint(&layers, noise, seed), centre, radius, click))
}

#[test]
fn a_ball_in_clutter_is_found_or_asked_about() {
    const SCENES: u64 = 200;
    // These once gave a circle too large and to one side.
    const HARD: [u64; 5] = [10431, 11503, 11523, 11850, 13973];
    let mut tally = Tally::default();
    for seed in (0..SCENES).chain(HARD) {
        let (image, centre, radius, click) = cluttered(seed).unwrap();
        match Object::guess(&image, click) {
            Guess::Clear(o) if is(&o, centre, radius) => tally.right += 1,
            Guess::Clear(o) => {
                println!("{seed}: {centre:?} {radius:.1} clicked {click:?} but {o:?}");
                tally.wrong += 1;
            }
            Guess::Unclear(all) if all.iter().any(|o| is(o, centre, radius)) => tally.asked += 1,
            Guess::Unclear(_) => tally.asked_without_it += 1,
            Guess::Nothing => tally.nothing += 1,
        }
    }
    println!("PASSMARK a click in clutter, {SCENES} scenes: {tally:?}");
    assert_eq!((tally.wrong, tally.nothing), (0, 0));
    assert!(tally.right > 9 * SCENES as usize / 10);
}

// ---- lab ----

/// The same pictures averaged, as when the shutter stays open.
fn paint_over(frames: &[Vec<Layer>], noise: f64, seed: u64) -> Yuv {
    const SUB: usize = 3;
    let mut random = Noise::new(seed);
    let mut data = Vec::new();
    for j in 0..HEIGHT {
        for i in 0..WIDTH {
            let mut sum = 0.0;
            for layers in frames {
                for k in 0..SUB * SUB {
                    let inside = |n: usize| (n as f64 + 0.5) / SUB as f64;
                    let p = Point::new(i as f64 + inside(k % SUB), j as f64 + inside(k / SUB));
                    sum += layers.iter().rev().find_map(|l| l(p)).unwrap_or(100.0);
                }
            }
            let grey = sum / (SUB * SUB * frames.len()) as f64 + noise * random.gaussian();
            data.push(grey.round().clamp(0.0, 255.0) as u8);
        }
    }
    data.resize(Yuv::byte_len(WIDTH, HEIGHT), 128);
    Yuv::new(WIDTH, HEIGHT, data).unwrap()
}

type Turn = [[f64; 3]; 3];

fn turned(random: &mut Noise) -> Turn {
    let q: [f64; 4] = std::array::from_fn(|_| random.gaussian());
    let n = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    let [w, x, y, z] = q.map(|v| v / n);
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
        ],
        [
            2.0 * (x * y + w * z),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - w * x),
        ],
        [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

/// A ball whose colour depends on the place on it.
fn sphere(
    centre: Point,
    radius: f64,
    turn: Turn,
    grey: impl Fn([f64; 3], [f64; 3]) -> f64 + 'static,
) -> Layer {
    Box::new(move |p| {
        let (x, y) = ((p.x - centre.x) / radius, (p.y - centre.y) / radius);
        let left = 1.0 - x * x - y * y;
        (left > 0.0).then(|| {
            let seen = [x, y, left.sqrt()];
            let own = std::array::from_fn(|r| (0..3).map(|c| turn[r][c] * seen[c]).sum());
            grey(own, seen)
        })
    })
}

fn icosahedron() -> Vec<[f64; 3]> {
    let g = 0.5 * (1.0 + 5.0f64.sqrt());
    let n = (1.0 + g * g).sqrt();
    let mut all = vec![];
    for a in [-1.0, 1.0] {
        for b in [-g, g] {
            for v in [[0.0, a, b], [a, b, 0.0], [b, 0.0, a]] {
                all.push(v.map(|c| c / n));
            }
        }
    }
    all
}

/// What is drawn, where the ball is, and the click.
fn special(kind: &str, seed: u64) -> (Yuv, Point, f64, Point) {
    let mut random = Noise::new(seed * 31 + kind.len() as u64);
    let turn = turned(&mut random);
    let mut within = |a: f64, b: f64| a + (b - a) * random.uniform();
    let noise = within(0.5, 4.0);
    let centre = Point::new(within(200.0, 280.0), within(140.0, 220.0));
    let away = |r: f64, a: f64, s: f64| Point::new(s * 0.6 * r, 0.0).rotated(a);
    if let Some(blur) = kind.strip_prefix("smear ") {
        let blur: f64 = blur.parse().unwrap();
        let board = within(40.0, 110.0);
        let radius = within(5.0, 0.35 * board);
        let wall = within(20.0, 235.0);
        let grey = |far: f64, from: f64, pick: f64| {
            let up = (255.0 - from - far).max(0.0);
            let down = (from - far).max(0.0);
            let at = pick * (up + down);
            if at < down {
                at
            } else {
                from + far + at - down
            }
        };
        let face = grey(60.0, wall, within(0.0, 1.0));
        let ball = grey(25.0, face, within(0.0, 1.0));
        let room = board - radius - 0.5 * blur * radius - 3.0;
        let middle = centre - Point::new(within(0.0, room.max(0.0)), 0.0).rotated(within(0.0, 6.3));
        let along = Point::new(blur * radius, 0.0).rotated(within(0.0, 6.3));
        let count = ((blur * radius).ceil() as usize).max(1);
        let frames: Vec<Vec<Layer>> = (0..count)
            .map(|n| {
                let at = centre + along * ((n as f64 + 0.5) / count as f64 - 0.5);
                let wall: Layer = Box::new(move |_| Some(wall));
                vec![wall, disc(middle, board, face), disc(at, radius, ball)]
            })
            .collect();
        let click = centre + away(radius, within(0.0, 6.3), within(0.0, 1.0));
        return (paint_over(&frames, noise, seed), centre, radius, click);
    }
    let radius = 10.0 * within(0.0, 1.6).exp();
    let click = centre + away(radius, within(0.0, 6.3), within(0.0, 1.0));
    let wall_grey = if kind == "football" {
        within(90.0, 170.0)
    } else {
        within(0.0, 60.0) + if within(0.0, 1.0) < 0.5 { 0.0 } else { 190.0 }
    };
    let wall: Layer = Box::new(move |_| Some(wall_grey));
    let depth = within(0.0, 60.0);
    let shine = within(0.0, 60.0);
    let light = move |s: [f64; 3]| {
        let lit = (0.5 * s[2] - 0.6 * s[1] - 0.6 * s[0]).max(0.0);
        depth * (s[2] - 1.0) + shine * lit.powi(12)
    };
    let ball = match kind {
        "shaded" => {
            let base = if wall_grey > 128.0 {
                within(60.0, 130.0)
            } else {
                within(150.0, 200.0)
            };
            sphere(centre, radius, turn, move |_, s| base + light(s))
        }
        "football" => {
            let spots = icosahedron();
            sphere(centre, radius, turn, move |o, s| {
                let near = spots
                    .iter()
                    .map(|v| v[0] * o[0] + v[1] * o[1] + v[2] * o[2])
                    .fold(-1.0, f64::max);
                (if near > 0.93 { 30.0 } else { 225.0 }) + 0.5 * light(s)
            })
        }
        "beach" => sphere(centre, radius, turn, move |o, s| {
            let part = ((o[1].atan2(o[0]) + 3.1416) / 1.0472) as usize;
            [220.0, 60.0, 220.0, 120.0, 220.0, 90.0, 220.0][part.min(6)] + 0.5 * light(s)
        }),
        "basketball" => sphere(centre, radius, turn, move |o, s| {
            let line = o[0].abs() < 0.035 || o[1].abs() < 0.035 || (o[2].abs() - 0.6).abs() < 0.035;
            (if line { 30.0 } else { 130.0 }) + 0.5 * light(s)
        }),
        "two tone" => sphere(centre, radius, turn, move |o, s| {
            (if o[2] > 0.0 { 200.0 } else { 90.0 }) + 0.5 * light(s)
        }),
        _ => unreachable!(),
    };
    (paint(&[wall, ball], noise, seed), centre, radius, click)
}

fn answer(name: &str, seed: u64, image: &Yuv, centre: Point, radius: f64, click: Point) {
    let g = Object::guess(image, click);
    let kind = match &g {
        Guess::Clear(o) if is(o, centre, radius) => "RIGHT",
        Guess::Clear(_) => "WRONG",
        Guess::Unclear(all) if all.iter().any(|o| is(o, centre, radius)) => "ASKED",
        Guess::Unclear(_) => "WITHOUT",
        Guess::Nothing => "NOTHING",
    };
    if let Guess::Unclear(all) = Object::guess(image, click) {
        for o in all {
            let again = Object::sized(image, o.centre, o.radius);
            if again.is_cut(image) {
                println!(
                    "CUTCHOICE|{name}|{seed}|{:.1}|{}",
                    o.radius,
                    is(&o, centre, radius)
                );
            }
        }
    }
    println!("ANSWER|{name}|{seed}|{kind}|{}|true={radius:.1}", "none");
}

#[test]
fn a_lab_probes() {
    let from: u64 = std::env::var("FROM").unwrap().parse().unwrap();
    std::thread::scope(|s| {
        for part in 0..4 {
            s.spawn(move || {
                for seed in (from..from + 400).filter(|n| n % 4 == part) {
                    for kind in [
                        "smear 0",
                        "smear 0.5",
                        "smear 1",
                        "smear 1.5",
                        "smear 2.5",
                        "smear 4",
                        "shaded",
                        "football",
                        "beach",
                        "basketball",
                        "two tone",
                    ] {
                        let (image, centre, radius, click) = special(kind, seed);
                        answer(kind, seed, &image, centre, radius, click);
                    }
                }
                for seed in (0..200).filter(|n| n % 4 == part) {
                    if let Some((image, centre, radius, click)) = cluttered(seed) {
                        answer("clutter test", seed, &image, centre, radius, click);
                    }
                }
            });
        }
    });
}

#[test]
fn a_lab_places() {
    use tracker_core::demo;
    let share = |name: &str, image: &Yuv, centre: Point, radius: f64| {
        let n = 12;
        for j in -n..=n {
            for i in -n..=n {
                let away = Point::new(f64::from(i), f64::from(j)) * (radius / f64::from(n));
                if away.length() <= 0.95 * radius {
                    answer(
                        name,
                        ((j + n) * 25 + i + n) as u64,
                        image,
                        centre,
                        radius,
                        centre + away,
                    );
                }
            }
        }
    };
    let folder = std::env::temp_dir().join(format!("asks-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("demo.mp4");
    demo::write(&path).unwrap();
    let video = tracker_core::video::Video::open(&path).unwrap();
    for frame in [0, 20, 40] {
        let picture = video
            .frames(frame, tracker_core::video::Picture::Yuv)
            .unwrap()
            .next()
            .unwrap()
            .unwrap();
        share(
            &format!("sample {frame}"),
            &picture.into_yuv().unwrap(),
            demo::pixel(demo::time(frame)),
            14.0,
        );
    }
    for radius in [14.0, 30.0] {
        let plain = Scene {
            radius,
            noise: 2.0,
            marking: Scene::default().ball,
            ..Scene::default()
        };
        share(
            &format!("plain {radius}"),
            &plain.render(
                Pose {
                    centre: Point::new(300.3, 200.8),
                    angle: 0.4,
                },
                1,
            ),
            Point::new(300.3, 200.8),
            radius,
        );
        let marked = Scene {
            radius,
            noise: 2.0,
            ..Scene::default()
        };
        share(
            &format!("marked {radius}"),
            &marked.render(
                Pose {
                    centre: Point::new(300.3, 200.8),
                    angle: 0.4,
                },
                1,
            ),
            Point::new(300.3, 200.8),
            radius,
        );
    }
}

#[test]
fn a_lab_clutter() {
    for (name, start) in [("clutter fresh", 170_000)] {
        let began = std::time::Instant::now();
        std::thread::scope(|s| {
            for part in 0..4 {
                s.spawn(move || {
                    let mut spent = 0.0;
                    for seed in (start..start + 4000).filter(|n| n % 4 == part) {
                        if let Some((image, centre, radius, click)) = cluttered(seed) {
                            let t = std::time::Instant::now();
                            let _ = std::hint::black_box(Object::guess(&image, click));
                            spent += t.elapsed().as_secs_f64();
                            answer(name, seed, &image, centre, radius, click);
                        }
                    }
                    println!("TIME {name} {:.1} ms a click", spent);
                });
            }
        });
        println!("{name}: {:.0} s", began.elapsed().as_secs_f64());
    }
}
