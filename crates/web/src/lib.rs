//! The part of the browser version that is not JavaScript: which frames a file shows
//! and when, and pictures as the tracker expects them. Decoding is left to the
//! browser, and everything happens on the student's own computer.

pub mod edits;
pub mod order;
pub mod picture;
pub mod shape;

use std::sync::Arc;
use tracker_core::video::{Feed, Ratio, Video, VideoError};
use wasm_bindgen::prelude::*;

/// When each frame of a clip is shown, and which packet of the file holds it.
#[wasm_bindgen]
pub struct Timing(order::Order);

#[wasm_bindgen]
impl Timing {
    /// `ticks` is the time of every packet in the order stored, `resolution` how many
    /// make a second. For MP4 and MOV, `moov` holds the contents of that box.
    #[wasm_bindgen(constructor)]
    pub fn new(
        ticks: &[f64],
        resolution: f64,
        moov: Option<Vec<u8>>,
        track: u32,
    ) -> Result<Self, JsError> {
        let shown = moov.map_or(Ok(edits::ALL), |moov| edits::shown(&moov, track))?;
        let ticks: Vec<_> = ticks.iter().map(|tick| tick.round() as i64).collect();
        order::base(resolution)
            .and_then(|base| order::order(base, &ticks, &shown))
            .map(Self)
            .ok_or_else(|| VideoError::Unreadable("It holds no frames.".into()).into())
    }

    /// The number of the frame in each packet, or -1 if it is not shown.
    pub fn numbers(&self) -> Vec<i32> {
        let number = |n: &Option<usize>| n.map_or(-1, |n| n as i32);
        self.0.numbers.iter().map(number).collect()
    }
}

/// How stored pictures are to be shown. The pixel size is a width and a height, `turns`
/// are quarter turns clockwise, and mirroring comes after them.
#[wasm_bindgen]
pub struct Shape(shape::Shape);

#[wasm_bindgen]
impl Shape {
    #[wasm_bindgen(constructor)]
    pub fn new(
        width: usize,
        height: usize,
        pixel_width: u32,
        pixel_height: u32,
        turns: u32,
        mirrored: bool,
    ) -> Result<Self, JsError> {
        let pixel = Ratio {
            top: pixel_width.into(),
            bottom: pixel_height.into(),
        };
        Ok(Self(shape::Shape::new(
            (width, height),
            pixel,
            turns,
            mirrored,
        )?))
    }
}

/// How the bytes of one picture are laid out: the format, matrix and range of the
/// browser's frame, and the offset and stride of each plane.
#[wasm_bindgen]
pub struct Layout(picture::Layout);

#[wasm_bindgen]
impl Layout {
    #[wasm_bindgen(constructor)]
    pub fn new(
        format: &str,
        matrix: &str,
        full_range: bool,
        places: &[u32],
    ) -> Result<Self, JsError> {
        picture::Layout::new(format, matrix, full_range, places)
            .map(Self)
            .ok_or_else(unfamiliar)
    }
}

/// An open clip.
#[wasm_bindgen]
pub struct Clip {
    video: Video,
    shape: shape::Shape,
}

#[wasm_bindgen]
impl Clip {
    #[wasm_bindgen(constructor)]
    pub fn new(name: String, timing: Timing, shape: &Shape) -> Self {
        let source = Arc::new(Feed::default());
        Self {
            video: Video::new(name.into(), shape.0.shown, timing.0.times, source),
            shape: shape.0,
        }
    }

    #[wasm_bindgen(getter)]
    pub fn width(&self) -> usize {
        self.video.width
    }

    #[wasm_bindgen(getter)]
    pub fn height(&self) -> usize {
        self.video.height
    }

    /// Seconds from the first frame to each.
    pub fn times(&self) -> Vec<f64> {
        let frames = 0..self.video.frame_count();
        frames.map(|i| self.video.time(i)).collect()
    }

    /// The picture for tracking, planar 4:2:0, from the bytes a browser gave.
    pub fn picture(&self, layout: &Layout, data: &[u8]) -> Result<Vec<u8>, JsError> {
        let (width, height) = self.shape.stored;
        layout
            .0
            .read(data, width, height)
            .and_then(|image| self.shape.show(image))
            .map(|image| image.data)
            .ok_or_else(unfamiliar)
    }
}

fn unfamiliar() -> JsError {
    JsError::new(
        "This browser gives pictures in a form not known here. Try another browser, or the desktop version.",
    )
}
