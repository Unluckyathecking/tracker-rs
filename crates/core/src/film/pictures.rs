//! A folder of numbered pictures.

use super::FilmError;
use super::overlay::{Overlay, plain};
use super::shots::Shot;
use crate::video::VideoError;
use png::{BitDepth, ColorType, Compression, Encoder};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// Numbers have the same number of digits, so that sorting by name puts them in order.
const DIGITS: usize = 6;

/// Fill an empty folder. Pictures go by the number of their frame in the clip.
pub fn write(
    folder: &Path,
    size: (usize, usize),
    overlay: &Overlay,
    shots: impl Iterator<Item = Result<Shot, VideoError>>,
) -> Result<(), FilmError> {
    let mut times = String::from("picture,t (s)\n");
    for shot in shots {
        let shot = shot?;
        let name = format!("frame-{:0DIGITS$}.png", shot.index);
        picture(&folder.join(&name), size, &shot.timed.data)?;
        times += &format!("{name},{}\n", plain(overlay.time(shot.in_clip), 6));
    }
    fs::write(folder.join("times.csv"), times).map_err(FilmError::Io)
}

fn picture(path: &Path, (width, height): (usize, usize), rgba: &[u8]) -> io::Result<()> {
    // Nothing in a frame of a video lets anything through.
    let rgb: Vec<u8> = rgba
        .chunks_exact(4)
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut file = BufWriter::new(File::create_new(path)?);
    let mut encoder = Encoder::new(&mut file, width as u32, height as u32);
    encoder.set_color(ColorType::Rgb);
    encoder.set_depth(BitDepth::Eight);
    encoder.set_compression(Compression::Fast);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgb)?;
    writer.finish()?;
    file.flush()
}
