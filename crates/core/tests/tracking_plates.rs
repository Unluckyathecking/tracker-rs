//! A drag on something that is no block, before a plate that is, and on a block beside its twin.

#[allow(dead_code, reason = "only the damaged clips need all of it")]
mod made;

use made::clip;
use tracker_core::follow::{Run, Target};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::project::{Clip, Project, TrackedObject};
use tracker_core::synth::Noise;
use tracker_core::video::{Codec, Video, encode};

const WIDTH: usize = 480;
const HEIGHT: usize = 320;

/// A picture from the grey at each place, softened over a pixel, with a little noise.
fn draw(seed: u64, grey: impl Fn(Point) -> f64) -> Yuv {
    const SIDE: usize = 3;
    let mut noise = Noise::new(seed);
    let mut data = Vec::with_capacity(Yuv::byte_len(WIDTH, HEIGHT));
    for (j, i) in (0..HEIGHT).flat_map(|j| (0..WIDTH).map(move |i| (j, i))) {
        let within = |n: usize| (n as f64 + 0.5) / SIDE as f64;
        let places = (0..SIDE * SIDE)
            .map(|n| Point::new(i as f64 + within(n % SIDE), j as f64 + within(n / SIDE)));
        let mean = places.map(&grey).sum::<f64>() / (SIDE * SIDE) as f64;
        data.push((mean + 2.0 * noise.gaussian()).round().clamp(0.0, 255.0) as u8);
    }
    data.resize(Yuv::byte_len(WIDTH, HEIGHT), 128);
    Yuv::new(WIDTH, HEIGHT, data).unwrap()
}

fn is_in(place: Point, half: Point) -> bool {
    place.x.abs() < half.x && place.y.abs() < half.y
}

/// A place that was found: its frame, how far off it is and whether it is on the list to check.
type Place = (usize, f64, bool);

/// Follow from a drag at `at(0)`, as the window does. Gives the places that were found, and
/// whether the drag was taken to mean a rectangle.
fn follow(
    name: &str,
    pictures: impl Iterator<Item = Yuv>,
    at: impl Fn(f64) -> Point,
    radius: f64,
) -> (Vec<Place>, bool) {
    let file = clip(&format!("plates-{name}.mp4"));
    encode(&file.0, 30.0, Codec::Mpeg4 { quality: 3 }, None, pictures).unwrap();
    let video = Video::open(&file.0).unwrap();
    let mut project = Project::new(Clip::of(&video));
    project.objects.push(TrackedObject::new("Thing"));
    let drag = Target {
        at: at(0.0),
        radius: Some(radius),
    };
    for step in Run::start(&video, 0, usize::MAX, drag, 0).unwrap() {
        project.record(0, &step.unwrap());
    }
    let to_check = project.to_check(0);
    let object = &project.objects[0];
    let places = object.marks.iter().map(|(frame, mark)| {
        let off = mark.pixel.distance(at(*frame as f64));
        (*frame, off, to_check.contains(frame))
    });
    (places.collect(), object.block(0).is_some())
}

/// Nothing in the first picture says that the plate was not meant, but it stays behind.
#[test]
fn what_leaves_a_plate_is_followed_and_not_the_plate() {
    const PICTURES: usize = 25;
    const RADIUS: f64 = 24.8;
    let size = 24.0;
    let an_l = |p: Point| is_in(p, Point::new(size, size)) && !(p.x > -4.0 && p.y < 4.0);
    let a_triangle = |p: Point| p.y < 0.6 * size && p.y > 1.7 * p.x.abs() - size;
    let shapes: [&dyn Fn(Point) -> bool; 2] = [&an_l, &a_triangle];
    let mut plates = 0;
    for (which, is_on) in shapes.into_iter().enumerate() {
        for (n, half) in [(53.0, 31.0), (40.0, 33.0), (34.0, 29.0)]
            .into_iter()
            .enumerate()
        {
            let start = Point::new(120.0, 110.0);
            let at = |k: f64| start + Point::new(0.3 * k * k, 0.12 * k * k);
            let pictures = (0..PICTURES).map(|k| {
                draw((100 * which + 10 * n + k) as u64, |p| {
                    if is_on(p - at(k as f64)) {
                        40.0
                    } else if is_in(p - start, Point::new(half.0, half.1)) {
                        120.0
                    } else {
                        190.0
                    }
                })
            });
            let name = format!("{which}-{n}");
            let (places, is_plate) = follow(&name, pictures, at, RADIUS);
            plates += usize::from(is_plate);
            assert!(places.len() >= PICTURES - 3, "{name}: {}", places.len());
            for (frame, off, is_listed) in places {
                assert!(off < 0.25 * RADIUS, "{name}: {off:.1} px off in {frame}");
                // Before it is clear which was meant, the plate draws the rectangle back.
                assert!(
                    off < 0.08 * RADIUS || is_listed,
                    "{name}: {off:.1} px off in {frame} and not to check"
                );
            }
        }
    }
    // Or this shows nothing.
    assert!(plates >= 3, "{plates} of 6");
}

/// The same between two pictures. Its circle also holds some of the plate, which is no longer
/// there, and nothing is known of the movement yet.
#[test]
fn what_leaves_a_plate_at_once_is_followed() {
    let an_l = |p: Point, size: f64| is_in(p, Point::new(size, size)) && !(p.x > -4.0 && p.y < 4.0);
    let a_triangle = |p: Point, size: f64| p.y < 0.6 * size && p.y > 1.7 * p.x.abs() - size;
    let shapes: [&dyn Fn(Point, f64) -> bool; 2] = [&an_l, &a_triangle];
    let things = [
        ("triangle", 1, 17.5, Point::new(23.4, 26.6)),
        ("large triangle", 1, 26.8, Point::new(35.1, 35.1)),
        ("l", 0, 18.8, Point::new(24.4, 22.1)),
    ];
    for (name, shape, size, half) in things {
        let is_on = shapes[shape];
        let start = Point::new(110.0, 100.0);
        let at = |k: f64| start + Point::new(0.88 * size * k, 0.18 * k * k);
        let pictures = (0..12).map(|k| {
            draw(k, |p| {
                if is_on(p - at(k as f64), size) {
                    60.0
                } else if is_in(p - start, half) {
                    110.0
                } else {
                    205.0
                }
            })
        });
        let (places, _) = follow(&format!("at-once-{name}"), pictures, at, 1.03 * size);
        assert!(places.len() >= 11, "{name}: {}", places.len());
        for (frame, off, _) in places {
            assert!(off < 0.25 * size, "{name}: {off:.1} px off in {frame}");
        }
    }
}

/// Both are hidden for a while. The block goes much further behind the hand than before it, so
/// that where it was expected there is only its twin, a little to the side.
#[test]
fn a_twin_close_beside_is_not_taken_for_the_block() {
    const PICTURES: usize = 20;
    let high = 12.0;
    let (hidden, seen) = (8.0, 12.0);
    let mut taken = Vec::new();
    for (n, (long, gap)) in [(3.0, 2.4), (3.0, 2.8), (6.0, 2.4)].into_iter().enumerate() {
        let half = Point::new(long * high, high);
        let start = Point::new(90.0, 120.0);
        let at = |k: f64| start + Point::new(2.0 * k + 25.0 * (k - hidden).clamp(0.0, 4.0), 0.0);
        let twin = start + Point::new(2.0 * seen, gap * high);
        let pictures = (0..PICTURES).map(|k| {
            let now = k as f64;
            draw((100 * n + k) as u64, |p| {
                if now > hidden && now < seen {
                    110.0 + 8.0 * (0.1 * p.x).sin()
                } else if is_in(p - at(now), half) || is_in(p - twin, half) {
                    60.0
                } else {
                    180.0
                }
            })
        });
        let (places, is_block) = follow(&format!("twin-{n}"), pictures, at, 0.95 * half.x);
        assert!(is_block, "{n}: no rectangle");
        let wrong = places.into_iter().filter(|(_, off, _)| *off > 0.5 * high);
        taken.extend(wrong.map(|(frame, off, _)| (n, frame, off)));
    }
    assert!(taken.is_empty(), "{taken:.1?}");
}
