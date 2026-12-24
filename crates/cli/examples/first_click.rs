//! What the program does with single clicks, before it follows anything.
//!
//! `first_click CLIPS CLICKS` reads lines of `number,file,frame,x,y` and prints, for each,
//! its number, a tab and what `Follower::start` answered: the mark it placed, or why not.
//! It works with every version, as any new answer is printed in full.

use anyhow::{Context, Result};
use std::path::PathBuf;
use tracker_core::follow::{Follower, Target};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::video::{Picture, Video};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let clips = PathBuf::from(args.next().context("Say where the clips are.")?);
    let clicks = std::fs::read_to_string(args.next().context("Say which clicks to try.")?)?;
    let mut at: Option<(String, usize, f64, Yuv)> = None;
    for line in clicks.lines() {
        let parts: Vec<&str> = line.split(',').collect();
        let (file, frame) = (parts[1], parts[2].parse::<usize>()?);
        if !matches!(&at, Some((f, n, ..)) if f == file && *n == frame) {
            let video = Video::open(&clips.join(file))?;
            let mut frames = video.frames(frame, Picture::Yuv)?;
            let picture = frames.next().context("That frame is missing.")??;
            anyhow::ensure!(picture.index == frame, "That frame is missing.");
            let time = picture.time;
            let image = picture.into_yuv().context("That frame is damaged.")?;
            at = Some((file.into(), frame, time, image));
        }
        let (.., time, image) = at.as_ref().context("There is no picture.")?;
        let target = Target {
            at: Point::new(parts[3].parse()?, parts[4].parse()?),
            radius: None,
        };
        match Follower::start(image, *time, target, 0) {
            Ok((_, mark)) => println!(
                "{}\tPlaced {},{},{}",
                parts[0], mark.pixel.x, mark.pixel.y, mark.radius
            ),
            Err(why) => println!("{}\t{why:?}", parts[0]),
        }
    }
    Ok(())
}
