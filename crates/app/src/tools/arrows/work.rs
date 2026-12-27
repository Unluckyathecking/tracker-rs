//! The vectors of the points, and where their arrows go in the picture.

use super::mass::Mass;
use super::model::{Kind, Settings, metres};
use super::steps;
use super::vector::Found;
use crate::model::Session;
use tracker_core::analysis::{Analysis, Quantity, Row};
use tracker_core::calibration::Mapping;
use tracker_core::geom::{Measured, Point};
use tracker_core::kinematics::Vector;
use tracker_core::measure::is_in_view;

/// How long the usual arrow is, as a part of the shorter side of the picture.
const USUAL: f64 = 0.25;

/// So many pixels away the end of an arrow is no use, and too far to draw to.
const FAR: f64 = 1e5;

/// Shorter than this, in pixels of the video, nobody sees which way it points.
const SHORT: f64 = 4.0;

/// Where a vector goes in the picture, in its pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Drawn {
    /// From the object to the tip. A lens that bends the picture bends it too.
    Arrow(Vec<Point>),
    /// Which way it points is not known.
    Unknown,
    /// It would end where the picture shows nothing of the plane that is measured.
    TooLong,
}

#[derive(Clone, Debug)]
pub struct Arrow {
    pub kind: Kind,
    pub found: Found,
    pub drawn: Drawn,
    /// The edge of where it could end, if all of that can be drawn.
    pub edge: Vec<Point>,
}

/// The arrows of one point.
#[derive(Clone, Debug)]
pub struct Here {
    pub frame: usize,
    pub time: f64,
    pub to_check: bool,
    pub tail: Point,
    pub arrows: Vec<Arrow>,
}

/// All arrows of the chosen object, in order of their frames.
#[derive(Clone, Debug, Default)]
pub struct Work {
    pub all: Vec<Here>,
    /// The length that stands for 1 of its unit, for each of [`Kind::ALL`].
    lengths: [Option<f64>; 4],
    pub unit: String,
}

/// What the vectors of a session are worked out from.
struct Given<'a> {
    analysis: &'a Analysis,
    mass: Option<Mass>,
    /// Metres in the unit of length, if it is a real one.
    metres: Option<f64>,
}

impl Given<'_> {
    /// `None` for a point without a speed, or without what else this takes.
    fn find(&self, row: &Row, kind: Kind) -> Option<Found> {
        let (vector, x, y, size) = if kind.comes_from_speed() {
            let v = row.state.velocity?;
            (v, Quantity::Vx, Quantity::Vy, Quantity::Speed)
        } else {
            let a = row.state.acceleration?;
            (a, Quantity::Ax, Quantity::Ay, Quantity::Acceleration)
        };
        let size = self.analysis.value(row, size)?;
        let sides = self.sides(row, vector, [x, y])?;
        // A wrong length along one line makes both parts wrong in the same proportion.
        let line = Some(self.analysis.scale_error).filter(|error| error.is_finite());
        let stretch = line.unwrap_or(0.0);
        let parts = Point::new(vector.x.value, vector.y.value);
        if !kind.needs_mass() {
            return Some(Found::new(parts, size, sides, stretch));
        }
        let mass = self.mass?.measured();
        let times = mass.value * self.metres?;
        let share = mass.sigma / mass.value;
        let size = Measured::new(
            size.value * times,
            times * size.sigma.hypot(size.value * share),
        );
        Some(Found::new(
            parts * times,
            size,
            sides.map(|side| side * times),
            stretch.hypot(share),
        ))
    }

    /// The errors that can turn a vector.
    fn sides(&self, row: &Row, vector: Vector, of: [Quantity; 2]) -> Option<[f64; 2]> {
        let own = [vector.x.sigma, vector.y.sigma];
        if self.analysis.scale_error.is_finite() {
            return Some(own);
        }
        // An error of a rectangle or of marks can turn it, and how the errors of both
        // parts go together is not told. Twice the variance is enough for any way.
        let whole = |quantity| Some(self.analysis.value(row, quantity)?.sigma);
        let whole = [whole(of[0])?, whole(of[1])?];
        let side = |k: usize| (2.0 * whole[k].powi(2) - own[k].powi(2)).max(0.0).sqrt();
        Some([side(0), side(1)])
    }
}

/// Where in the picture a place on the plane is, if the picture shows that at all.
/// `step` is how far it is from the object, which sets how exact this has to be.
fn seen(mapping: &Mapping, from: Point, at: Point, step: f64) -> Option<Point> {
    let pixel = mapping.to_pixel(at);
    // Past the horizon, or where a lens folds the picture, there are numbers as well, but
    // they lead somewhere else.
    let is_right = pixel.is_finite()
        && pixel.distance(from) <= FAR
        && is_in_view(mapping, pixel)
        && mapping.to_world(pixel).distance(at) <= 1e-3 * step;
    is_right.then_some(pixel)
}

/// The way through the picture from the object to this far from it on the plane.
fn way(mapping: &Mapping, from: Point, by: Point, is_bent: bool) -> Option<Vec<Point>> {
    const PARTS: usize = 16;
    let start = mapping.to_world(from);
    let step = by.length();
    // A tilted camera leaves straight lines straight, and a lens does not.
    let parts = if is_bent { PARTS } else { 1 };
    let along = (1..=parts).map(|n| n as f64 / parts as f64);
    let mut way = vec![from];
    for part in along {
        way.push(seen(mapping, from, start + by * part, step)?);
    }
    Some(way)
}

/// The length for 1 of the unit that suits most of these arrows.
fn usual(mapping: &Mapping, shorter_side: f64, vectors: &[(Point, Found)]) -> f64 {
    let far = |(from, found): &(Point, Found)| {
        // How many pixels there are to a length here, in this direction.
        let world = mapping.to_world(*from);
        let pixel = world.distance(mapping.to_world(*from + Point::new(1.0, 0.0)));
        let size = found.parts.length();
        let near = mapping.to_pixel(world + found.parts * (pixel / size));
        // With no direction there is only the line round where it could end to be seen.
        let reach = match found.direction {
            Some(_) => size,
            None => size + 2.0 * found.size.sigma,
        };
        reach * near.distance(*from) / pixel
    };
    let sizes = |only_known: bool| {
        let fits = |(_, found): &&(Point, Found)| !only_known || found.direction.is_some();
        let sizes = vectors.iter().filter(fits).map(far);
        let mut sizes: Vec<f64> = sizes.filter(|s| s.is_finite() && *s > 0.0).collect();
        sizes.sort_by(f64::total_cmp);
        sizes
    };
    let mut all = sizes(true);
    if all.is_empty() {
        all = sizes(false);
    }
    // The few that are far larger, as at a bounce, may go off the picture. If they had to
    // fit, no other could be seen.
    let large = all.get(all.len().saturating_sub(1) * 9 / 10);
    large.map_or(1.0, |size| USUAL * shorter_side / size)
}

impl Work {
    pub fn of(session: &Session) -> Self {
        let Ok(settings) = Settings::of(session) else {
            return Self::default();
        };
        let Ok(mapping) = session.project().mapping() else {
            return Self::default();
        };
        let analysis = session.analysis();
        let given = Given {
            analysis,
            mass: settings.mass(session, session.chosen_object().number),
            metres: metres(session).ok(),
        };
        let marks = &session.object().marks;
        let points = analysis.rows.iter().filter_map(|row| {
            let tail = marks.get(&row.frame)?.pixel;
            Some(Here {
                frame: row.frame,
                time: row.state.time,
                to_check: row.to_check,
                tail,
                arrows: Vec::new(),
            })
        });
        let mut work = Self {
            all: points.collect(),
            lengths: [None; 4],
            unit: analysis.unit.clone(),
        };
        let rows = analysis.rows.iter();
        let rows: Vec<&Row> = rows.filter(|row| marks.contains_key(&row.frame)).collect();
        let side = session.clip.width.min(session.clip.height) as f64;
        let is_bent = session.project().calibration.lens.bulge != 0.0;
        for (n, kind) in Kind::ALL.into_iter().enumerate() {
            let look = settings.look(kind);
            if !look.is_on {
                continue;
            }
            let vectors: Vec<Option<Found>> =
                rows.iter().map(|row| given.find(row, kind)).collect();
            // For 1 of what the vector is in, in the project's own length.
            let units = given.metres.filter(|_| kind.needs_mass()).unwrap_or(1.0);
            let length = look.length.unwrap_or_else(|| {
                let with = work.all.iter().zip(&vectors);
                let with: Vec<_> = with
                    .filter_map(|(here, v)| Some((here.tail, (*v)?)))
                    .collect();
                steps::round(usual(&mapping, side, &with) * units)
            });
            work.lengths[n] = Some(length);
            for (here, found) in work.all.iter_mut().zip(vectors) {
                let Some(found) = found else { continue };
                here.arrows.push(draw(
                    &mapping,
                    here.tail,
                    kind,
                    found,
                    length / units,
                    is_bent,
                ));
            }
        }
        work
    }

    pub fn length(&self, kind: Kind) -> Option<f64> {
        let n = Kind::ALL.iter().position(|k| *k == kind)?;
        self.lengths[n]
    }

    pub fn at(&self, frame: usize) -> Option<&Here> {
        let k = self.all.binary_search_by_key(&frame, |here| here.frame);
        Some(&self.all[k.ok()?])
    }

    /// The points up to this frame, without the one in it.
    pub fn before(&self, frame: usize) -> &[Here] {
        &self.all[..self.all.partition_point(|here| here.frame < frame)]
    }
}

fn draw(
    mapping: &Mapping,
    tail: Point,
    kind: Kind,
    found: Found,
    length: f64,
    is_bent: bool,
) -> Arrow {
    let by = found.parts * length;
    let drawn = match (found.direction, way(mapping, tail, by, is_bent)) {
        (None, _) => Drawn::Unknown,
        (Some(_), None) => Drawn::TooLong,
        (Some(_), Some(way)) => Drawn::Arrow(way),
    };
    let start = mapping.to_world(tail);
    let edge = found.edge().and_then(|edge| {
        let far = edge.iter().map(|p| p.length()).fold(0.0, f64::max);
        let corner = |p: Point| seen(mapping, tail, start + p * length, far * length);
        edge.into_iter().map(corner).collect()
    });
    Arrow {
        kind,
        found,
        drawn,
        edge: edge.unwrap_or_default(),
    }
}

impl Arrow {
    /// Whether it can be drawn but not seen.
    pub fn is_short(&self) -> bool {
        match &self.drawn {
            Drawn::Arrow(way) => way[0].distance(way[way.len() - 1]) < SHORT,
            Drawn::Unknown | Drawn::TooLong => false,
        }
    }

    /// Whether the picture ends before the arrow does.
    pub fn leaves(&self, picture: (usize, usize)) -> bool {
        match &self.drawn {
            Drawn::Arrow(way) => !is_inside(picture, way[way.len() - 1]),
            Drawn::Unknown | Drawn::TooLong => false,
        }
    }

    /// Whether any of the line round where it could end is in the picture.
    pub fn shows_edge(&self, picture: (usize, usize)) -> bool {
        self.edge.iter().any(|at| is_inside(picture, *at))
    }
}

fn is_inside((width, height): (usize, usize), at: Point) -> bool {
    (0.0..=width as f64).contains(&at.x) && (0.0..=height as f64).contains(&at.y)
}
