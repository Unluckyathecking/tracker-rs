//! Small pictures of the click, of each refusal and of a few finds, to look at
//! once and throw away.

use anyhow::Result;
use std::io::Write;
use std::path::{Path, PathBuf};
use tracker_core::follow::Step;
use tracker_core::geom::Point;
use tracker_core::image::Yuv;

const HALF: usize = 110;
const MOST: usize = 14;

pub struct Seen {
    name: String,
    folder: PathBuf,
    last: Point,
    shown: usize,
}

impl Seen {
    pub fn new(name: &str, folder: &Path, click: Point) -> Self {
        Self {
            name: name.to_owned(),
            folder: folder.to_owned(),
            last: click,
            shown: 0,
        }
    }

    pub fn show(&mut self, step: &Step) -> Result<()> {
        if let Ok(mark) = step.found {
            self.last = mark.pixel;
        }
        // The first few frames, then every refusal.
        let wanted = self.shown < 3 || (step.found.is_err() && self.shown < MOST);
        if !wanted {
            return Ok(());
        }
        self.shown += 1;
        let circle = step.found.ok().map(|m| (m.pixel, m.radius));
        let word = if circle.is_some() { "found" } else { "missed" };
        let file = format!("{}-{:04}-{word}.ppm", self.name, step.frame);
        write(&self.folder.join(file), &step.picture, self.last, circle)
    }
}

/// A square about a place, in colour, with a thin circle where the object is.
fn write(to: &Path, image: &Yuv, about: Point, circle: Option<(Point, f64)>) -> Result<()> {
    let start = |at: f64, size: usize| (at.max(0.0) as usize).saturating_sub(HALF).min(size);
    let (left, top) = (start(about.x, image.width), start(about.y, image.height));
    let width = (2 * HALF).min(image.width - left);
    let height = (2 * HALF).min(image.height - top);
    let mut out = std::io::BufWriter::new(std::fs::File::create(to)?);
    writeln!(out, "P6 {width} {height} 255")?;
    for y in top..top + height {
        for x in left..left + width {
            let here = Point::new(x as f64 + 0.5, y as f64 + 0.5);
            let on = circle.is_some_and(|(c, r)| (here.distance(c) - r).abs() < 0.6);
            let colour = if on {
                [255, 0, 255]
            } else {
                colour(image, x, y)
            };
            out.write_all(&colour)?;
        }
    }
    out.flush()?;
    Ok(())
}

fn colour(image: &Yuv, x: usize, y: usize) -> [u8; 3] {
    let at = |plane: usize, x: usize, y: usize| {
        let (bytes, width, _) = image.plane(plane);
        f64::from(bytes[y * width + x])
    };
    let light = 1.164 * (at(0, x, y) - 16.0);
    let (u, v) = (at(1, x / 2, y / 2) - 128.0, at(2, x / 2, y / 2) - 128.0);
    let parts = [
        light + 1.793 * v,
        light - 0.213 * u - 0.533 * v,
        light + 2.112 * u,
    ];
    parts.map(|p| p.clamp(0.0, 255.0) as u8)
}
