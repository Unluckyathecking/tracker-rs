//! Lines over the picture at round real distances from zero.

use super::Session;
use super::words::tidy_unit;
use tracker_core::calibration::{Mapping, Scale};
use tracker_core::geom::Point;
use tracker_core::measure::is_in_view;

/// More would only hide the picture.
const MOST: f64 = 60.0;

/// Pieces of a line, as a bent lens bends it.
const PIECES: usize = 24;

pub struct Grid {
    /// From one line to the next, as text with its unit.
    pub step: String,
    /// Each in the video's pixels.
    pub lines: Vec<Vec<Point>>,
}

impl Session {
    /// A grid along the axes, with lines at least about `apart` pixels from each other
    /// in the middle of the picture.
    pub fn grid(&self, apart: f64) -> Option<Grid> {
        let mapping = self.project().mapping().ok()?;
        let calibration = &self.project().calibration;
        let bounds = Bounds::of(&mapping, self.clip.width as f64, self.clip.height as f64)?;
        let mut step = round_up(apart * bounds.pixel)?;
        while bounds.size() / step > MOST {
            step = round_up(step * 1.5)?;
        }
        // A tilted plane, a bent lens or marks along a ruler can all bend a line or cut it.
        let is_plain = calibration.lens.bulge == 0.0
            && calibration.marks_between.is_empty()
            && !matches!(calibration.scale, Some(Scale::Rectangle { .. }));
        let pieces = if is_plain { 1 } else { PIECES };
        let Bounds { low, high, .. } = bounds;
        let mut lines = Vec::new();
        for at in marks(low.x, high.x, step) {
            let ends = (Point::new(at, low.y), Point::new(at, high.y));
            lines.extend(seen(&mapping, ends, pieces, step));
        }
        for at in marks(low.y, high.y, step) {
            let ends = (Point::new(low.x, at), Point::new(high.x, at));
            lines.extend(seen(&mapping, ends, pieces, step));
        }
        let step = format!("{step} {}", tidy_unit(calibration.unit()));
        Some(Grid { step, lines })
    }
}

/// The part of the real plane that the picture shows.
struct Bounds {
    low: Point,
    high: Point,
    /// The real size of a pixel in the middle.
    pixel: f64,
}

impl Bounds {
    fn of(mapping: &Mapping, width: f64, height: f64) -> Option<Self> {
        const ACROSS: usize = 12;
        let part = |n: usize| n as f64 / ACROSS as f64;
        let places = (0..=ACROSS).flat_map(|x| (0..=ACROSS).map(move |y| (part(x), part(y))));
        let places = places.map(|(x, y)| Point::new(x * width, y * height));
        let real = places
            .filter(|place| is_in_view(mapping, *place))
            .map(|place| mapping.to_world(place));
        let bounds = real.fold(None, |bounds: Option<(Point, Point)>, p| {
            let (low, high) = bounds.unwrap_or((p, p));
            Some((
                Point::new(low.x.min(p.x), low.y.min(p.y)),
                Point::new(high.x.max(p.x), high.y.max(p.y)),
            ))
        });
        let (low, high) = bounds?;
        let middle = Point::new(width / 2.0, height / 2.0);
        let beside = middle + Point::new(1.0, 0.0);
        let pixel = mapping.to_world(middle).distance(mapping.to_world(beside));
        (low.is_finite() && high.is_finite()).then_some(Self { low, high, pixel })
    }

    fn size(&self) -> f64 {
        (self.high.x - self.low.x).max(self.high.y - self.low.y)
    }
}

/// The next of 1, 2 and 5 times a power of ten that is no smaller.
fn round_up(least: f64) -> Option<f64> {
    if !(1e-30..=1e30).contains(&least) {
        return None;
    }
    let power = least.log10().floor() as i32;
    // Read as text, or 0.1 would not be exactly that.
    let steps = [(1, power), (2, power), (5, power), (1, power + 1)];
    let mut steps = steps
        .into_iter()
        .filter_map(|(n, power)| format!("{n}e{power}").parse().ok());
    steps.find(|step: &f64| *step >= least * (1.0 - 1e-9))
}

/// Every whole number of steps between two places.
fn marks(low: f64, high: f64, step: f64) -> impl Iterator<Item = f64> {
    let (first, last) = ((low / step).ceil(), (high / step).floor());
    let count = (last - first).clamp(-1.0, MOST) as i32;
    (0..=count).map(move |n| (first + f64::from(n)) * step)
}

/// The parts of a real line that the camera can see.
fn seen(mapping: &Mapping, ends: (Point, Point), pieces: usize, step: f64) -> Vec<Vec<Point>> {
    let along = |n: usize| ends.0 + (ends.1 - ends.0) * (n as f64 / pieces as f64);
    let pixel = |real: Point| {
        let pixel = mapping.to_pixel(real);
        let is_seen = pixel.is_finite()
            && is_in_view(mapping, pixel)
            && mapping.to_world(pixel).distance(real) < 1e-3 * step;
        is_seen.then_some(pixel)
    };
    let pixels: Vec<_> = (0..=pieces).map(|n| pixel(along(n))).collect();
    let parts = pixels.split(Option::is_none).filter(|part| part.len() > 1);
    parts
        .map(|part| part.iter().flatten().copied().collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::testing::{opened, session};

    #[test]
    fn steps_are_round() {
        for (least, step) in [
            (0.07, 0.1),
            (0.1, 0.1),
            (0.11, 0.2),
            (0.3, 0.5),
            (0.51, 1.0),
            (45.0, 50.0),
            (1000.0, 1000.0),
            (2.1e-7, 5e-7),
        ] {
            assert_eq!(round_up(least), Some(step), "{least}");
        }
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(round_up(bad), None);
        }
    }

    /// Whether each line stays at a round distance along one of the axes.
    fn assert_round(session: &Session, grid: &Grid, step: f64) {
        let mapping = session.project().mapping().unwrap();
        for line in &grid.lines {
            let real: Vec<_> = line.iter().map(|p| mapping.to_world(*p)).collect();
            let is_round = |of: fn(&Point) -> f64| {
                let near = |at: f64| (at / step - (at / step).round()).abs() < 1e-2;
                let same = |p: &Point| (of(p) - of(&real[0])).abs() < 1e-2 * step;
                near(of(&real[0])) && real.iter().all(same)
            };
            assert!(is_round(|p| p.x) || is_round(|p| p.y), "{real:?}");
        }
    }

    #[test]
    fn lines_are_at_round_distances_from_a_zero_with_tilted_axes() {
        let mut session = session();
        session.draw_line(Point::new(50.0, 100.0), Point::new(50.0, 300.0));
        session.length_text = "2".into();
        session.set_length();
        session.put_zero(Point::new(-133.0, 77.0)).unwrap();
        session.set_axes_angle(0.3).unwrap();
        let grid = session.grid(45.0).unwrap();
        assert_eq!(grid.step, "0.5 m");
        assert!(grid.lines.len() > 20, "{}", grid.lines.len());
        assert_round(&session, &grid, 0.5);
    }

    /// A lens that bulges puts even marks closer together near the edges.
    #[test]
    fn lines_bend_as_marks_along_a_ruler_show_that_the_picture_does() {
        let mark = |n: i32| {
            let along = f64::from(n) / 4.0;
            Point::new(320.0 + 290.0 * along * (1.0 - 0.06 * along * along), 200.0)
        };
        let mut opened = opened();
        let calibration = &mut opened.project.calibration;
        calibration.scale = Some(Scale::Line {
            a: mark(-4),
            b: mark(4),
            length: 0.8,
        });
        calibration.marks_between = (-3..4).map(mark).collect();
        let session = Session::new(opened);
        let grid = session.grid(45.0).unwrap();
        assert!(grid.lines.iter().any(|line| line.len() > 2));
        assert_round(
            &session,
            &grid,
            grid.step.trim_end_matches(" m").parse().unwrap(),
        );
    }

    #[test]
    fn without_a_scale_it_is_in_pixels() {
        let grid = session().grid(45.0).unwrap();
        assert_eq!(grid.step, "50 px");
        // 0 to 600 across and 0 to 450 up.
        assert_eq!(grid.lines.len(), 13 + 10);
    }

    /// Nobody can make the window draw without end.
    #[test]
    fn there_is_a_most_for_any_plane_and_lens() {
        let corners = [
            (100.0, 400.0),
            (500.0, 360.0),
            (320.0, 120.0),
            (300.0, 119.0),
        ];
        for bulge in [0.0, 0.4, -0.4, -9.0, 9.0] {
            for apart in [1e-9, 1.0, 45.0] {
                let mut opened = opened();
                let calibration = &mut opened.project.calibration;
                calibration.lens.bulge = bulge;
                calibration.scale = Some(Scale::Rectangle {
                    corners: corners.map(|(x, y)| Point::new(x, y)),
                    width: 2.0,
                    height: 1.0,
                });
                let session = Session::new(opened);
                let lines = session.grid(apart).map_or(0, |grid| grid.lines.len());
                assert!(lines <= 2 * 61 * PIECES, "{lines}");
            }
        }
    }
}
