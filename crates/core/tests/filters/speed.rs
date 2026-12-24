//! Sharing the work between threads, and what each filter costs.

use crate::tools::{clip_of, filtered, from, grain, player};
use std::slice::from_ref;
use std::time::Instant;
use tracker_core::filters::{
    Average, Chain, Clip, Combine, Filter, FilterError, Object, Player, Resize, Strobe, Trails,
};
use tracker_core::image::Yuv;

/// An example of every filter, and heavier settings for some.
fn all(clip: Clip) -> Vec<Filter> {
    let object = Object::Light;
    let mut filters = Filter::examples(clip);
    filters.extend([
        Filter::Average(Average {
            frames: 50,
            combine: Combine::Mean,
        }),
        Filter::Trails(Trails { frames: 50, object }),
        Filter::Strobe(Strobe {
            every: 1,
            flashes: 50,
            object,
        }),
        Filter::Resize(Resize {
            width: 2 * clip.width,
            height: 2 * clip.height,
        }),
    ]);
    filters
}

#[test]
fn threads_do_not_change_a_byte() {
    for (width, height) in [(37, 21), (64, 48), (5, 2), (1, 1)] {
        let pictures: Vec<Yuv> = (0..6).map(|i| grain(width, height, i)).collect();
        for filter in all(clip_of(&pictures)) {
            let alone = filtered(from_ref(&filter), &pictures, 5);
            for threads in [2, 3, 8] {
                let mut player = player(from_ref(&filter), &pictures).with_threads(threads);
                let shared = player.picture(5, |i| from(&pictures, i)).unwrap();
                assert!(*shared == alone, "{threads} threads change {filter:?}");
            }
        }
    }
}

const FRAMES: usize = 60;

/// Run it by hand, in a release build:
/// `cargo test --release -p tracker-core --test filters -- --ignored --nocapture`
#[test]
#[ignore = "a measurement, not a check"]
fn cost_of_each_filter_at_1080p() {
    let pictures: Vec<Yuv> = (0..4).map(|i| grain(1920, 1080, i)).collect();
    let clip = Clip {
        frames: FRAMES,
        ..clip_of(&pictures)
    };
    println!("milliseconds a frame on 1 and on 4 threads, then once to set up");
    for filter in all(clip) {
        let began = Instant::now();
        let make = || Chain::new(from_ref(&filter), clip).unwrap();
        drop(make());
        let set_up = began.elapsed().as_secs_f64() * 1e3;
        let [one, four] = [1, 4].map(|n| cost(Player::new(make()).with_threads(n), &pictures));
        println!("{one:7.2} {four:7.2} {set_up:7.1}  {filter:?}");
    }
}

/// The middle cost of the last ten frames, without that of reading the video.
fn cost(mut player: Player, pictures: &[Yuv]) -> f64 {
    let mut costs: Vec<f64> = (0..FRAMES)
        .map(|index| {
            let mut reading = 0.0;
            let began = Instant::now();
            let fetch = |i: usize| -> Result<Yuv, FilterError> {
                let began = Instant::now();
                let picture = pictures[i % pictures.len()].clone();
                reading += began.elapsed().as_secs_f64();
                Ok(picture)
            };
            player.picture(index, fetch).unwrap();
            (began.elapsed().as_secs_f64() - reading) * 1e3
        })
        .skip(FRAMES - 10)
        .collect();
    costs.sort_by(f64::total_cmp);
    costs[5]
}
