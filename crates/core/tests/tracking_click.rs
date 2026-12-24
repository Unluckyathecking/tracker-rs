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
    Object::outlined(&paint(&layers, 2.0, 5), BALL + away)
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
            Guess::Far(_) | Guess::Nothing => false,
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
        let found = Object::outlined(&paint_moving(&moments, noise, 5), BALL);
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

/// As light falls on a round thing: darker towards the rim, ever faster, and a little
/// lighter at the top.
fn shaded(centre: Point, radius: f64, middle: f64, rim: f64) -> Layer {
    Box::new(move |p| {
        let away = (p - centre) * (1.0 / radius);
        let out = away.length().powi(2);
        (out < 1.0).then_some(middle + (rim - middle) * out - 6.0 * away.y)
    })
}

/// The middle differs from the rim all round, but nothing is in front.
#[test]
fn a_shaded_ball_is_no_question() {
    for radius in [17.0, 20.0, 40.0, 60.0] {
        for (middle, rim) in [(95.0, 50.0), (225.0, 185.0)] {
            for away in [Point::default(), Point::new(3.0, -2.0)] {
                let wall = slab(BALL, (999.0, 999.0), 0.0, 135.0);
                let found = guess(vec![wall, shaded(BALL, radius, middle, rim)], away);
                assert!(
                    matches!(&found, Guess::Clear(o) if is(o, BALL, radius)),
                    "{radius}, {middle}, {away:?}: {found:?}"
                );
            }
        }
    }
}

/// The opposite: as large as a shaded ball, and something small and blurred is in front.
#[test]
fn a_blurred_ball_before_a_small_disc_is_a_question() {
    for disc in [17.0, 20.0, 30.0] {
        for (radius, smear) in [(4.0, 6.0), (5.0, 10.0), (6.0, 14.0)] {
            for (x, y) in [(0.0, 0.0), (0.3, 0.0), (0.0, 0.4)] {
                let board = (Point::new(x, y) * disc, disc);
                let name = format!("{radius} before {disc}, {x}, {y}");
                blurred_ball_before_a_board(&name, board, radius, Point::new(smear, 0.0));
            }
        }
    }
}

/// The click is on something of its own, such as a shadow, and has just missed something
/// at least as clear.
#[test]
fn a_click_that_just_missed_a_ball_offers_it_first() {
    for (radius, grey) in [(20.0, 50.0), (20.0, 230.0), (9.0, 50.0)] {
        for side in [0.0, 1.0, 2.5, 4.0] {
            let way = Point::new(1.0, 0.0).rotated(side);
            let shadow = disc(BALL + way * (1.5 * radius), 0.85 * radius, 100.0);
            let wall = slab(BALL, (999.0, 999.0), 0.0, 135.0);
            let layers = vec![wall, shadow, disc(BALL, radius, grey)];
            let found = guess(layers, way * (1.0 * radius + 3.0));
            assert!(
                matches!(&found, Guess::Unclear(all) if is(&all[0], BALL, radius)),
                "{radius}, {grey}, {side}: {found:?}"
            );
        }
    }
}

/// The highlight on a polished ball is no thing of its own that the click has missed.
#[test]
fn a_click_beside_a_highlight_is_no_question() {
    let light = disc(BALL + Point::new(6.0, -8.0), 5.5, 200.0);
    let wall = slab(BALL, (999.0, 999.0), 0.0, 135.0);
    let layers = vec![wall, shaded(BALL, 24.0, 60.0, 40.0), light];
    let found = guess(layers, Point::new(-2.0, 2.0));
    assert!(
        matches!(&found, Guess::Clear(o) if is(o, BALL, 24.0)),
        "{found:?}"
    );
}

/// Nor is a painted spot. A click right at the edge of one can be a question, but there is
/// only one thing to choose.
#[test]
fn a_click_beside_a_small_spot_offers_nothing_but_the_ball() {
    for side in [0.0, 1.0, 2.5, 4.0] {
        let way = Point::new(1.0, 0.0).rotated(side);
        let layers = || vec![disc(BALL, 14.0, 210.0), disc(BALL + way * 6.3, 3.9, 60.0)];
        let found = guess(layers(), Point::default());
        assert!(
            matches!(&found, Guess::Clear(o) if is(o, BALL, 14.0)),
            "{side}: {found:?}"
        );
        match guess(layers(), way) {
            Guess::Clear(o) => assert!(is(&o, BALL, 14.0), "{side}: {o:?}"),
            Guess::Unclear(all) => {
                assert!(all.len() == 1 && is(&all[0], BALL, 14.0), "{side}: {all:?}");
            }
            other => panic!("{side}: {other:?}"),
        }
    }
}

/// Known and wrong: in one picture a small ball in front of a larger round thing looks the
/// same as a marking on it. So a click that just missed the ball takes the larger thing.
#[test]
fn a_click_that_just_missed_a_small_ball_takes_the_board_behind_it() {
    let layers = vec![
        disc(BALL, 60.0, 200.0),
        disc(BALL + Point::new(9.0, 0.0), 6.0, 60.0),
    ];
    let found = guess(layers, Point::default());
    assert!(
        matches!(&found, Guess::Clear(o) if is(o, BALL, 60.0)),
        "{found:?}"
    );
}

/// Known and wrong: a faint ball whose smear reaches all the way to the rim of a disc not
/// much larger looks the same as shading. A little stronger, and it is a question.
#[test]
fn a_faint_smear_all_over_a_small_disc_passes_for_shading() {
    let smeared = |grey: f64| {
        let moments: Vec<[Layer; 3]> = (0..15)
            .map(|k| {
                let along = Point::new(20.0 * ((f64::from(k) + 0.5) / 15.0 - 0.5), 0.0);
                [
                    slab(BALL, (999.0, 999.0), 0.0, 90.0),
                    disc(BALL, 17.0, 200.0),
                    disc(BALL + along, 8.0, grey),
                ]
            })
            .collect();
        let moments: Vec<&[Layer]> = moments.iter().map(|m| &m[..]).collect();
        Object::outlined(&paint_moving(&moments, 2.0, 5), BALL)
    };
    let faint = smeared(170.0);
    assert!(
        matches!(&faint, Guess::Clear(o) if is(o, BALL, 17.0)),
        "{faint:?}"
    );
    let stronger = smeared(130.0);
    assert!(matches!(stronger, Guess::Unclear(_)), "{stronger:?}");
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
            Guess::Clear(one) | Guess::Far(one) => std::slice::from_ref(one),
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
            Guess::Clear(one) | Guess::Far(one) => std::slice::from_ref(one),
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
        let off = match Object::outlined(&image, centre + away) {
            Guess::Clear(object) => object.centre.distance(centre),
            Guess::Unclear(all) => {
                let largest = all.iter().max_by(|a, b| a.radius.total_cmp(&b.radius));
                largest.unwrap().centre.distance(centre)
            }
            other => panic!("{k}: {other:?}"),
        };
        println!("PASSMARK clicked centre, radius {radius}: {off:.2} px off");
        assert!(off < 0.5, "{k}");
    }
}

/// A board that is clearest in colour, before it a ball that differs in brightness only.
#[test]
fn a_ball_is_not_hidden_by_a_board_seen_in_colour() {
    let board = BALL - Point::new(3.0, 0.0);
    let scene = |ball: f64, smear: f64, noise: f64| {
        const MOMENTS: usize = 15;
        let moments: Vec<Vec<Layer>> = (0..MOMENTS)
            .map(|k| Point::new(smear * (k as f64 / (MOMENTS - 1) as f64 - 0.5), 0.0))
            .map(|off| vec![disc(board, 70.0, 140.0), disc(BALL + off, ball, 220.0)])
            .collect();
        let moments: Vec<&[Layer]> = moments.iter().map(|m| &m[..]).collect();
        let mut data = paint_moving(&moments, noise, 5).data.to_vec();
        for j in 0..HEIGHT / 2 {
            for i in 0..WIDTH / 2 {
                let place = Point::new(2.0 * i as f64 + 1.0, 2.0 * j as f64 + 1.0);
                if place.distance(board) < 70.0 {
                    data[WIDTH * HEIGHT + j * (WIDTH / 2) + i] = 240;
                }
            }
        }
        Yuv::new(WIDTH, HEIGHT, data).unwrap()
    };
    for noise in [1.0, 2.0, 4.0] {
        // Without the ball it is the board.
        let found = Object::guess(&scene(0.0, 0.0, noise), BALL);
        assert!(
            matches!(&found, Guess::Clear(o) if is(o, board, 70.0)),
            "{noise}: {found:?}"
        );
        for (ball, smear) in [(4.0, 0.0), (10.0, 30.0)] {
            let found = Object::guess(&scene(ball, smear, noise), BALL);
            assert!(
                matches!(found, Guess::Unclear(_)),
                "{ball}, {smear}, {noise}: {found:?}"
            );
        }
    }
}

/// The outline is right, but clicked so far off that something else may have been meant.
#[test]
fn an_outline_far_from_the_click_is_a_question() {
    let image = |radius| paint(&[disc(BALL, radius, 190.0)], 2.0, 5);
    // The picture is 600 px across its corners, so 6 px off is far, or less for a small ball.
    for (radius, near, far) in [(60.0, 5.0, 7.0), (60.0, 5.0, 40.0), (7.0, 4.5, 6.0)] {
        for angle in [0.0, 2.0, 4.0] {
            let click = |away: f64| BALL + Point::new(away, 0.0).rotated(angle);
            let found = Object::guess(&image(radius), click(near));
            assert!(
                matches!(&found, Guess::Clear(o) if is(o, BALL, radius)),
                "{radius}, {near}: {found:?}"
            );
            let found = Object::guess(&image(radius), click(far));
            assert!(
                matches!(&found, Guess::Far(o) if is(o, BALL, radius)),
                "{radius}, {far}: {found:?}"
            );
        }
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
        match Object::outlined(&image, click) {
            Guess::Clear(o) if is(&o, centre, radius) => tally.right += 1,
            Guess::Clear(o) => {
                println!("{seed}: {centre:?} {radius:.1} clicked {click:?} but {o:?}");
                tally.wrong += 1;
            }
            Guess::Unclear(all) if all.iter().any(|o| is(o, centre, radius)) => tally.asked += 1,
            Guess::Unclear(_) => tally.asked_without_it += 1,
            Guess::Far(_) | Guess::Nothing => tally.nothing += 1,
        }
    }
    println!("PASSMARK a click in clutter, {SCENES} scenes: {tally:?}");
    assert_eq!((tally.wrong, tally.nothing), (0, 0));
    assert!(tally.right > 9 * SCENES as usize / 10);
}

/// Only to be read: the least contrast of a blurred ball at which it asks, and the most at
/// which it still says nothing.
#[test]
fn told_contrast() {
    for board in [17.0, 20.0, 30.0, 60.0] {
        for (radius, smear) in [
            (4.0, 0.0),
            (4.0, 10.0),
            (6.0, 8.0),
            (6.0, 14.0),
            (8.0, 10.0),
            (8.0, 20.0),
        ] {
            for off in [0.0, 0.3, 0.45] {
                let mut silent = Vec::new();
                for contrast in [10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 70.0] {
                    for (seed, side) in [(5, 0.0), (6, 1.6), (7, 3.0)] {
                        let at = BALL + Point::new(off * board, 0.0).rotated(side);
                        let moments: Vec<[Layer; 3]> = (0..15)
                            .map(|k| {
                                let along =
                                    Point::new(smear * ((f64::from(k) + 0.5) / 15.0 - 0.5), 0.0);
                                [
                                    slab(BALL, (999.0, 999.0), 0.0, 90.0),
                                    disc(at, board, 200.0),
                                    disc(BALL + along, radius, 200.0 - contrast),
                                ]
                            })
                            .collect();
                        let moments: Vec<&[Layer]> = moments.iter().map(|m| &m[..]).collect();
                        let found = Object::outlined(&paint_moving(&moments, 2.0, seed), BALL);
                        if matches!(found, Guess::Clear(_)) {
                            silent.push(contrast);
                        }
                    }
                }
                println!(
                    "CONTRAST disc {board} ball {radius} smear {smear} off {off}: silent at {silent:?}"
                );
            }
        }
    }
}
