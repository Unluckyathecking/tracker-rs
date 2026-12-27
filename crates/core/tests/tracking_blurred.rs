//! An object that is blurred by its movement.

use tracker_core::follow::{Circle, Follower};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::Noise;
use tracker_core::track::Hold;

const WIDTH: usize = 420;
const HEIGHT: usize = 200;

/// A ball without a pattern flies off and is blurred along its path, so its size cannot be made
/// out. Its true size stays.
#[test]
fn a_ball_blurred_by_its_movement_is_followed_and_its_places_are_to_be_checked() {
    const PARTS: usize = 9;
    for seed in 0..4 {
        let at = |t: f64| {
            let t = (t - 2.0).max(0.0);
            Point::new(60.0 + 13.0 * t, 60.0 + 4.0 * t + 0.9 * t * t)
        };
        let picture = |k: usize| {
            let mut noise = Noise::new(seed * 1000 + k as u64);
            let open = |m: usize| at(k as f64 + 0.8 * ((m as f64 + 0.5) / PARTS as f64 - 0.5));
            let blurred: [Point; PARTS] = std::array::from_fn(open);
            let mut data = Vec::with_capacity(Yuv::byte_len(WIDTH, HEIGHT));
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    let place = Point::new(x as f64 + 0.5, y as f64 + 0.5);
                    let cover = |p: &Point| (13.5 - place.distance(*p)).clamp(0.0, 1.0);
                    let cover = blurred.iter().map(cover).sum::<f64>() / PARTS as f64;
                    let value = 190.0 - 120.0 * cover + 1.5 * noise.gaussian();
                    data.push(value.round().clamp(0.0, 255.0) as u8);
                }
            }
            data.resize(Yuv::byte_len(WIDTH, HEIGHT), 128);
            Yuv {
                width: WIDTH,
                height: HEIGHT,
                data,
            }
        };
        let circle = Circle::Drawn {
            centre: at(0.0),
            radius: 13.0,
        };
        let (mut follower, _) = Follower::start_on(&picture(0), 0.0, circle, 0).unwrap();
        let mut told = false;
        for k in 1..11 {
            let mark = follower.step(picture(k), k as f64 / 30.0);
            let mark = mark.unwrap_or_else(|miss| panic!("{seed}: {miss:?} in {k}"));
            let off = mark.pixel.distance(at(k as f64));
            assert!(off < 0.25 * 13.0, "{seed}: {off:.1} px off in {k}");
            told |= follower.hold() == Hold::Slid;
        }
        assert!(told, "{seed}");
    }
}
