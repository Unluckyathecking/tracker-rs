//! A second laboratory: an upright picture of a green pinboard with papers, a wooden
//! rule and a stand in front of it, and a bench with apparatus below.

use crate::paint::{Canvas, Cover, SOLID};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Colour, Noise};

pub const WIDTH: usize = 1000;
pub const HEIGHT: usize = 1300;

const WALL: Colour = [122.0, 122.0, 134.0];
const FELT: Colour = [92.0, 114.0, 108.0];
const PAPER: Colour = [190.0, 128.0, 128.0];
const PINK: Colour = [160.0, 122.0, 150.0];
const WOOD: Colour = [142.0, 104.0, 146.0];
const BENCH: Colour = [98.0, 112.0, 144.0];
const STEEL: Colour = [128.0, 129.0, 127.0];
const INK: Colour = [45.0, 128.0, 128.0];
const CASE: Colour = [38.0, 130.0, 126.0];
const CABLE: Colour = [85.0, 108.0, 195.0];
const BRASS: Colour = [150.0, 95.0, 140.0];

#[derive(Clone, Copy, Debug)]
pub enum Ball {
    Dark,
    Light,
    Orange,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Behind {
    /// Between the rule and the stand, over papers.
    Board,
    /// To the right of everything.
    Wall,
}

pub struct Lab {
    pub image: Yuv,
    pub ball: Point,
}

struct Room {
    canvas: Canvas,
    random: Noise,
}

fn soft(edge: f64, strength: f64) -> Cover {
    Cover { edge, strength }
}

pub fn lab(seed: u64, radius: f64, ball: Ball, behind: Behind) -> Lab {
    let mut room = Room {
        canvas: Canvas::new(WIDTH, HEIGHT, WALL),
        random: Noise::new(seed),
    };
    let on_board = Point::new(room.some(415.0, 500.0), room.some(260.0, 780.0));
    let on_wall = Point::new(room.some(840.0, 870.0), room.some(300.0, 700.0));
    let falls = room.some(0.0, std::f64::consts::TAU);
    let (lamp, height) = (room.some(-0.35, 0.35), room.some(0.1, 0.35));
    room.board();
    room.rule();
    room.stand();
    room.bench();
    let at = match behind {
        Behind::Board => on_board,
        Behind::Wall => on_wall,
    };
    room.ball(at, radius, ball, falls);
    let light = |p: Point| {
        let (x, y) = (p.x / WIDTH as f64 - 0.5, p.y / HEIGHT as f64 - 0.5);
        1.0 + lamp * x - height * y - 0.25 * (x * x + y * y)
    };
    let image = room.canvas.photo(light, 2.0, &mut room.random);
    Lab { image, ball: at }
}

impl Room {
    fn some(&mut self, least: f64, most: f64) -> f64 {
        least + (most - least) * self.random.uniform()
    }

    fn bar(&mut self, (x, y): (f64, f64), half: (f64, f64), turn: f64, cover: Cover, c: Colour) {
        self.canvas.bar(Point::new(x, y), half, turn, cover, c);
    }

    /// With a wooden frame, papers with lines of writing, pins and light from a window.
    fn board(&mut self) {
        self.bar((388.0, 482.0), (340.0, 412.0), 0.0, soft(24.0, 0.4), INK);
        self.bar((380.0, 470.0), (340.0, 410.0), 0.0, SOLID, WOOD);
        self.bar((380.0, 470.0), (326.0, 396.0), 0.0, SOLID, FELT);
        for k in 0..7 {
            let at = (self.some(130.0, 620.0), 130.0 + 115.0 * f64::from(k));
            let half = (self.some(35.0, 75.0), self.some(35.0, 60.0));
            let turn = self.some(-0.2, 0.2);
            self.paper(at, half, turn, if k % 3 == 1 { PINK } else { PAPER });
        }
        let x = self.some(200.0, 560.0);
        self.bar((x, 420.0), (45.0, 300.0), 0.35, soft(12.0, 0.25), PAPER);
    }

    fn paper(&mut self, (x, y): (f64, f64), half: (f64, f64), turn: f64, colour: Colour) {
        self.bar((x + 3.0, y + 4.0), half, turn, soft(6.0, 0.4), INK);
        self.bar((x, y), half, turn, SOLID, colour);
        let middle = Point::new(x, y);
        let lines = (half.1 / 6.0) as i32 - 1;
        for k in -lines..=lines {
            let long = self.some(0.4, 0.85) * half.0;
            let at = middle + Point::new(long - 0.85 * half.0, 6.0 * f64::from(k)).rotated(turn);
            self.canvas.bar(at, (long, 1.0), turn, soft(2.0, 0.6), INK);
        }
        let pin = middle + Point::new(0.0, 5.0 - half.1).rotated(turn);
        self.canvas.disc(pin, 4.5, SOLID, |_| CABLE);
    }

    /// A wooden rule that stands upright, with a line for each centimetre and numbers.
    fn rule(&mut self) {
        let x = self.some(285.0, 310.0);
        self.bar((x + 7.0, 505.0), (17.0, 460.0), 0.0, soft(9.0, 0.45), INK);
        self.bar((x, 500.0), (17.0, 460.0), 0.0, SOLID, WOOD);
        for k in 0..100 {
            let y = 48.0 + 9.1 * f64::from(k);
            let long = if k % 5 == 0 { 7.0 } else { 4.0 };
            self.bar((x + 17.0 - long, y), (long, 0.7), 0.0, SOLID, INK);
            if k % 10 == 0 {
                let half = (self.some(2.0, 3.0), 4.5);
                self.bar((x - 8.0, y), half, 0.0, soft(2.0, 0.8), INK);
                self.bar((x - 2.0, y), (1.2, 4.5), 0.0, soft(2.0, 0.8), INK);
            }
        }
    }

    /// A steel rod with two clamps and their round screws.
    fn stand(&mut self) {
        let x = self.some(618.0, 640.0);
        self.bar((x + 12.0, 560.0), (7.0, 480.0), 0.0, soft(10.0, 0.4), INK);
        self.bar((x, 550.0), (7.0, 480.0), 0.0, SOLID, STEEL);
        self.bar((x - 2.5, 550.0), (1.5, 480.0), 0.0, SOLID, PAPER);
        for least in [140.0, 640.0] {
            let y = self.some(least, least + 180.0);
            self.bar((x, y), (18.0, 15.0), 0.0, SOLID, CASE);
            self.bar((x - 45.0, y), (42.0, 5.0), 0.05, SOLID, STEEL);
            let screw = Point::new(x + 26.0, y);
            self.canvas.disc(screw, 11.0, SOLID, |_| BRASS);
            self.canvas.disc(screw, 5.0, SOLID, |_| CASE);
        }
    }

    /// With a power supply, a coil of cable and a mass.
    fn bench(&mut self) {
        self.bar((500.0, 1160.0), (520.0, 150.0), 0.0, SOLID, BENCH);
        self.bar((500.0, 1012.0), (520.0, 4.0), 0.0, SOLID, WOOD);
        for _ in 0..12 {
            let at = (self.some(0.0, 1000.0), self.some(1030.0, 1290.0));
            self.bar(at, (190.0, 1.5), 0.01, soft(3.0, 0.35), INK);
        }
        let x = self.some(150.0, 230.0);
        self.bar((x + 10.0, 1052.0), (120.0, 66.0), 0.0, soft(20.0, 0.5), INK);
        self.bar((x, 1040.0), (115.0, 62.0), 0.0, SOLID, CASE);
        self.bar((x - 45.0, 1020.0), (45.0, 20.0), 0.0, SOLID, PAPER);
        for k in 0..3 {
            let dial = Point::new(x - 60.0 + 60.0 * f64::from(k), 1075.0);
            self.canvas.disc(dial, 14.0, SOLID, |_| STEEL);
            self.canvas.bar(dial, (1.5, 12.0), 0.6, SOLID, INK);
        }
        let coil = Point::new(self.some(430.0, 540.0), 1170.0);
        for k in 0..5 {
            let size = 66.0 - 9.0 * f64::from(k);
            self.canvas.disc(coil, size, SOLID, |_| CABLE);
            self.canvas.disc(coil, size - 5.0, SOLID, |_| BENCH);
        }
        let x = self.some(760.0, 880.0);
        self.bar((x + 8.0, 1108.0), (34.0, 46.0), 0.0, soft(14.0, 0.5), INK);
        self.bar((x, 1100.0), (32.0, 44.0), 0.0, SOLID, BRASS);
        self.bar((x, 1050.0), (8.0, 12.0), 0.0, SOLID, BRASS);
    }

    /// Its shadow `falls` to another side in each laboratory, opposite the highlight.
    fn ball(&mut self, at: Point, radius: f64, ball: Ball, falls: f64) {
        let away = Point::new(falls.cos(), falls.sin());
        let shadow = at + away * (1.5 * radius);
        let cover = soft((0.5 * radius).max(4.0), 0.3);
        self.canvas.disc(shadow, 0.9 * radius, cover, |_| INK);
        let ([middle, blue, red], rim, shine) = match ball {
            Ball::Dark => ([70.0, 128.0, 128.0], 30.0, 120.0),
            Ball::Light => ([215.0, 127.0, 129.0], 175.0, 30.0),
            Ball::Orange => ([150.0, 72.0, 178.0], 115.0, 60.0),
        };
        self.canvas.disc(at, radius, SOLID, |q| {
            let glint = q.distance(away * -0.5) / 0.15;
            let out = q.length().min(1.0).powi(2);
            let grey = middle + (rim - middle) * out + shine * (-glint * glint).exp();
            [grey - 12.0 * (q.x * away.x + q.y * away.y), blue, red]
        });
    }
}
