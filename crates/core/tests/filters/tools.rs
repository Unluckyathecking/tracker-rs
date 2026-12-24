//! Shared by the filter tests.

use tracker_core::filters::{Chain, Clip, Filter, FilterError, Player};
use tracker_core::image::Yuv;
use tracker_core::synth::Noise;

pub fn clip_of(pictures: &[Yuv]) -> Clip {
    Clip {
        width: pictures[0].width,
        height: pictures[0].height,
        frames: pictures.len(),
    }
}

pub fn player(filters: &[Filter], pictures: &[Yuv]) -> Player {
    Player::new(Chain::new(filters, clip_of(pictures)).unwrap())
}

/// Filter one frame of a set of pictures, starting afresh.
pub fn filtered(filters: &[Filter], pictures: &[Yuv], index: usize) -> Yuv {
    let picture = player(filters, pictures).picture(index, |i| from(pictures, i));
    picture.unwrap().as_ref().clone()
}

pub fn from(pictures: &[Yuv], index: usize) -> Result<Yuv, FilterError> {
    Ok(pictures[index].clone())
}

/// A picture of random values.
pub fn grain(width: usize, height: usize, seed: u64) -> Yuv {
    let mut noise = Noise::new(seed);
    let bytes = Yuv::byte_len(width, height);
    let data = (0..bytes).map(|_| (noise.uniform() * 256.0) as u8);
    Yuv::new(width, height, data.collect()).unwrap()
}
