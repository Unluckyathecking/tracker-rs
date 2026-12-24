//! A ball in front of what stands about in a school laboratory: a board with a printed
//! scale, a tape measure, clamps, wires, screws and shadows, in uneven light.

use crate::paint::{Canvas, Cover, SHARP, SOLID};
use tracker_core::geom::Point;
use tracker_core::image::Yuv;
use tracker_core::synth::{Colour, Noise};

pub const WIDTH: usize = 960;
pub const HEIGHT: usize = 720;

// Brightness as measured in a film of a real experiment.
const WALL: Colour = [135.0, 131.0, 126.0];
const BOARD: Colour = [153.0, 129.0, 127.0];
const TAPE: Colour = [165.0, 81.0, 131.0];
const METAL: Colour = [106.0, 128.0, 128.0];
const RAIL: Colour = [165.0, 130.0, 126.0];
const INK: Colour = [70.0, 129.0, 127.0];
const RED: Colour = [95.0, 112.0, 185.0];
const BLUE: Colour = [85.0, 165.0, 105.0];
const WIRE: Colour = [60.0, 118.0, 142.0];
const DARK: Colour = [25.0, 128.0, 128.0];

/// Half the length and height of the board, and half the height of the tape under it.
const LONG: f64 = 430.0;
const HIGH: f64 = 60.0;
const TAPE_HIGH: f64 = 18.0;

/// How dark the shadow of the ball is, from 0 to 1.
const SHADE: f64 = 0.32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ball {
    /// Polished steel.
    Dark,
    /// White plastic.
    Light,
    /// A disc of white paper, as bright at its edge as in its middle.
    Flat,
    /// The same in grey paper, which stands out no more than its own shadow.
    Pale,
}

/// Brightness of a ball. The light in the room comes on top.
struct Look {
    middle: f64,
    rim: f64,
    /// How much darker it is at the bottom than half way up.
    below: f64,
    /// How much brighter it is in one small spot.
    shine: f64,
}

impl Ball {
    fn look(self) -> Look {
        let (middle, rim, below, shine) = match self {
            Self::Dark => (95.0, 50.0, 12.0, 150.0),
            Self::Light => (225.0, 185.0, 12.0, 25.0),
            Self::Flat => (225.0, 225.0, 0.0, 0.0),
            Self::Pale => (170.0, 170.0, 0.0, 0.0),
        };
        Look {
            middle,
            rim,
            below,
            shine,
        }
    }

    /// Whether a spot on it stands out more than its edge does from its middle.
    pub fn has_highlight(self) -> bool {
        let look = self.look();
        look.shine > (look.middle - look.rim).abs()
    }

    /// Whether it gets smoothly darker, without a highlight.
    pub fn is_shaded(self) -> bool {
        let look = self.look();
        !self.has_highlight() && (look.middle - look.rim).abs() + look.below > 0.0
    }

    /// Whether its edge stands out hardly more than that of its shadow.
    pub fn is_faint(self, behind: Behind) -> bool {
        let ground = match behind {
            Behind::Board => BOARD[0],
            Behind::Wall => WALL[0],
        };
        let shade = SHADE * (ground - DARK[0]);
        (self.look().rim - ground).abs() < 1.5 * shade
    }
}

/// What the ball is in front of.
#[derive(Clone, Copy, Debug)]
pub enum Behind {
    Board,
    /// A corner without wires or shadows, other than its own. Only laboratories 1 to 4 were
    /// looked at for this.
    Wall,
}

pub struct Lab {
    pub image: Yuv,
    pub ball: Point,
}

/// The board can be tilted a little, and all that is on it with it.
struct Bench {
    canvas: Canvas,
    middle: Point,
    tilt: f64,
    random: Noise,
}

fn shadow(edge: f64, strength: f64) -> Cover {
    Cover { edge, strength }
}

/// The same colour in less light.
fn dim([grey, blue, red]: Colour, light: f64) -> Colour {
    [grey * light, blue, red]
}

/// Another laboratory for each seed.
pub fn lab(seed: u64, radius: f64, ball: Ball, behind: Behind) -> Lab {
    let mut random = Noise::new(seed);
    let mut some = |least: f64, most: f64| least + (most - least) * random.uniform();
    let middle = Point::new(some(460.0, 500.0), some(320.0, 380.0));
    let (tilt, lamp) = (some(-0.03, 0.03), some(-0.15, 0.15));
    let place = Point::new(some(170.0, 260.0), some(-14.0, 12.0));
    let gap = some(15.0, 40.0);
    let mut bench = Bench {
        canvas: Canvas::new(WIDTH, HEIGHT, WALL),
        middle,
        tilt,
        random,
    };
    bench.wall();
    bench.clamps();
    bench.board();
    bench.scale(place.x - radius - gap);
    bench.tape();
    bench.rail();
    let at = match behind {
        Behind::Board => bench.on(place.x, place.y),
        Behind::Wall => Point::new(70.0, 660.0),
    };
    bench.ball(at, radius, ball);
    let light = |p: Point| {
        let (x, y) = (p.x / WIDTH as f64 - 0.5, p.y / HEIGHT as f64 - 0.5);
        1.0 + lamp * x - 0.2 * y - 0.35 * (x * x + y * y)
    };
    let image = bench.canvas.photo(light, 1.5, &mut bench.random);
    Lab { image, ball: at }
}

impl Bench {
    fn some(&mut self, least: f64, most: f64) -> f64 {
        least + (most - least) * self.random.uniform()
    }

    /// A place on the board, from its middle.
    fn on(&self, x: f64, y: f64) -> Point {
        self.middle + Point::new(x, y).rotated(self.tilt)
    }

    fn bar(&mut self, (x, y): (f64, f64), half: (f64, f64), cover: Cover, colour: Colour) {
        let at = self.on(x, y);
        self.canvas.bar(at, half, self.tilt, cover, colour);
    }

    /// Soft shadows and a few loose wires.
    fn wall(&mut self) {
        for _ in 0..6 {
            let at = Point::new(self.some(0.0, 960.0), self.some(0.0, 720.0));
            let half = (self.some(20.0, 70.0), self.some(20.0, 120.0));
            let turn = self.some(-0.6, 0.6);
            let cover = shadow(30.0, 0.35);
            self.canvas.bar(at, half, turn, cover, DARK);
        }
        for _ in 0..3 {
            let (x, bend) = (self.some(-300.0, 300.0), self.some(40.0, 160.0));
            for k in 0..400 {
                let along = f64::from(k) / 400.0;
                let sag = bend * (3.0 * along).sin();
                let at = self.on(x + sag, 60.0 + 330.0 * along);
                self.canvas.disc(at, 2.5, SOLID, |_| WIRE);
            }
        }
    }

    /// Blocks above and below the board, each with a bright front and its shadow.
    fn clamps(&mut self) {
        for k in 0..4 {
            for side in [-1.0, 1.0] {
                let x = -330.0 + 210.0 * f64::from(k) + self.some(-40.0, 40.0);
                let y = side * self.some(115.0, 150.0);
                self.bar((x + 30.0, y - 14.0), (50.0, 40.0), shadow(22.0, 0.45), DARK);
                self.bar((x, y), (14.0, 60.0), SOLID, dim(METAL, 0.9));
                self.bar((x, y), (46.0, 30.0), SOLID, METAL);
                self.bar((x + 34.0, y), (14.0, 32.0), SOLID, RAIL);
                self.bar((x + 34.0, y + 30.0), (9.0, 5.0), SOLID, DARK);
            }
        }
    }

    fn board(&mut self) {
        self.bar((6.0, 8.0), (LONG, HIGH), shadow(16.0, 0.4), DARK);
        self.bar((0.0, 0.0), (LONG, HIGH), SOLID, BOARD);
        self.bar((0.0, -HIGH), (LONG, 1.0), shadow(SHARP, 0.6), DARK);
        for _ in 0..5 {
            let at = (self.some(-400.0, 400.0), self.some(-50.0, -30.0));
            self.screw(at);
        }
    }

    fn screw(&mut self, (x, y): (f64, f64)) {
        let (at, size) = (self.on(x, y), self.some(3.0, 6.0));
        self.canvas
            .disc(at, size, SOLID, |q| dim(METAL, 1.0 - 0.3 * (q.x + q.y)));
        self.canvas.bar(at, (size, 0.8), 0.7, SOLID, DARK);
    }

    /// Lines and numbers up to `end`.
    fn scale(&mut self, end: f64) {
        self.bar(
            ((end - LONG) / 2.0, 26.0),
            ((end + LONG) / 2.0, 0.6),
            SOLID,
            INK,
        );
        self.ruler(end, 14.0, 1.0, INK);
    }

    /// Yellow, with lines from both edges.
    fn tape(&mut self) {
        let y = HIGH + TAPE_HIGH - 6.0;
        self.bar((0.0, y + 5.0), (LONG, TAPE_HIGH), shadow(10.0, 0.5), DARK);
        self.bar((0.0, y), (LONG, TAPE_HIGH), SOLID, TAPE);
        self.ruler(LONG, y - TAPE_HIGH + 6.0, 1.0, INK);
        self.ruler(LONG, y + TAPE_HIGH - 6.0, -1.0, INK);
        for k in 0..4 {
            let x = -340.0 + 200.0 * f64::from(k);
            self.bar((x, y), (13.0, 6.0), SOLID, RED);
        }
    }

    /// A line every few pixels, some longer, and marks as large as printed numbers.
    fn ruler(&mut self, end: f64, y: f64, way: f64, ink: Colour) {
        let mut x = -LONG + 10.0;
        let mut k = 0;
        while x < end {
            let long = match k % 10 {
                0 => 7.0,
                5 => 5.0,
                _ => 3.0,
            };
            self.bar((x, y + way * (long - 6.0)), (0.6, long), SOLID, ink);
            if k % 5 == 0 {
                for digit in [-4.0, 3.0] {
                    let half = (self.some(1.0, 2.2), 3.6);
                    let at = (x + digit, y + way * 14.0);
                    self.bar(at, half, shadow(2.0, 0.8), ink);
                }
            }
            x += 7.0;
            k += 1;
        }
    }

    /// Bright metal along the bottom, with holes and a label.
    fn rail(&mut self) {
        let y = HIGH + 2.0 * TAPE_HIGH + 12.0;
        self.bar((0.0, y), (LONG, 18.0), SOLID, RAIL);
        self.bar((0.0, y + 18.0), (LONG, 1.5), SOLID, DARK);
        for k in 0..6 {
            let at = self.on(-380.0 + 140.0 * f64::from(k), y + 4.0);
            self.canvas.disc(at, 4.0, SOLID, |_| DARK);
        }
        let x = self.some(150.0, 330.0);
        self.bar((x, y - 11.0), (42.0, 6.0), SOLID, BLUE);
    }

    /// Its shadow falls on the board behind it, down and to the left.
    fn ball(&mut self, at: Point, radius: f64, ball: Ball) {
        let behind = at + Point::new(-1.0, 1.1) * radius;
        let edge = (0.3 * radius).max(3.0);
        let cover = shadow(edge, SHADE);
        self.canvas.disc(behind, 0.85 * radius, cover, |_| DARK);
        let look = ball.look();
        self.canvas.disc(at, radius, SOLID, |q| {
            let glint = q.distance(Point::new(0.25, -0.35)) / 0.2;
            let out = q.length().min(1.0).powi(2);
            let grey =
                look.middle + (look.rim - look.middle) * out + look.shine * (-glint * glint).exp();
            [grey - look.below * q.y, 129.0, 127.0]
        });
    }
}
