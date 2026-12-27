//! What is drawn on each picture. Sizes are for one 480 pixels high, and grow with it.

use super::drawings::Drawings;
use super::letters::Line;
use super::{Film, Shape, Track};
use crate::geom::Point;
use crate::project::TrackedObject;
use crate::video::Video;
use resvg::tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Stroke,
    Transform,
};

const LETTER_SIZE: f64 = 16.0;
const AXIS_LENGTH: f64 = 58.0;
const LEAST_RING: f64 = 6.0;
/// Around text, up to the edge of the picture.
const GAP: f64 = 8.0;
const LONGEST_NAME: usize = 40;

const WHITE: [u8; 3] = [255; 3];

pub struct Overlay<'a> {
    film: &'a Film,
    size: (usize, usize),
    /// Pixels of the picture for each pixel of the clip, across and down.
    scale: Point,
    /// Pixels for each unit that the sizes above are in.
    unit: f64,
    objects: Vec<Drawn<'a>>,
    /// The objects' paths so far, on nothing. They only grow, so a long clip takes no
    /// longer for each picture than a short one.
    paths: Pixmap,
    /// The first frame whose marks are not on them yet.
    next: usize,
    axes: Option<Axes>,
    drawings: Drawings<'a>,
    /// The corner of the picture that the time stands in.
    time_at: Point,
}

/// An object, and how far its path has been drawn.
struct Drawn<'a> {
    track: &'a Track,
    object: &'a TrackedObject,
    to_check: Vec<usize>,
    name: Option<Line>,
    /// The last place that the path went through, and its frame.
    last: Option<(usize, Point)>,
}

/// In pixels of the picture.
struct Axes {
    zero: Point,
    /// The way that x and y go, and their names.
    ways: [(Point, Option<Line>); 2],
}

impl<'a> Overlay<'a> {
    /// Nothing if there is no such picture.
    pub fn new(film: &'a Film, video: &Video, size: (usize, usize)) -> Option<Self> {
        let project = &film.project;
        let (width, height) = (size.0 as f64, size.1 as f64);
        let scale = Point::new(width / video.width as f64, height / video.height as f64);
        let unit = (width.min(height) / 480.0).max(0.75);
        let line = |text: &str| {
            let line = Line::new(text, (LETTER_SIZE * unit) as f32);
            line.filter(|_| film.words)
        };
        let objects = film.tracks.iter().filter_map(|track| {
            Some(Drawn {
                track,
                object: project.objects.get(track.object)?,
                to_check: project.to_check(track.object),
                name: line(&shortened(&track.name)),
                last: None,
            })
        });
        // As in the window.
        let [along, up] = project.axes();
        let axes = Axes {
            zero: placed(project.zero().place, scale),
            ways: [(along, line("x")), (up, line("y"))],
        };
        let mut overlay = Self {
            film,
            size,
            scale,
            unit,
            objects: objects.collect(),
            paths: Pixmap::new(size.0 as u32, size.1 as u32)?,
            next: film.range.start,
            axes: film.axes.then_some(axes),
            drawings: Drawings::new(film, Point::new(width, height), scale),
            time_at: Point::default(),
        };
        if film.words {
            overlay.time_at = overlay.free_corner();
        }
        Some(overlay)
    }

    /// The first corner in which the time covers no words of the drawings at any moment, so
    /// that it never moves. If there is none, the one where it covers the least.
    fn free_corner(&self) -> Point {
        let (width, height) = (self.size.0 as f64, self.size.1 as f64);
        let plates = self.drawings.plates(self.film);
        if plates.is_empty() {
            return Point::default();
        }
        let clip = &self.film.project.clip;
        let ends = [0.0, clip.frames as f64 / clip.rate];
        let sizes = ends.map(|end| {
            let time = Line::new(&self.clock(end), (LETTER_SIZE * self.unit) as f32);
            time.map_or((0, 0), |time| (time.pixels.width(), time.pixels.height()))
        });
        let [first, last] = sizes;
        // With a little room, as other digits can be wider.
        let room = 2.0 * GAP * self.unit;
        let time = Point::new(
            f64::from(first.0.max(last.0)) + room,
            f64::from(first.1.max(last.1)) + room,
        );
        let covered = |at: Point| -> f64 {
            let from = Point::new((at.x - time.x).max(0.0), (at.y - time.y).max(0.0));
            let along = |from: f64, size: f64, plate: f64, long: f64| {
                ((from + size).min(plate + long) - from.max(plate)).max(0.0)
            };
            let of = plates.iter().map(|plate| {
                along(from.x, time.x, plate.corner.x, plate.size.x)
                    * along(from.y, time.y, plate.corner.y, plate.size.y)
            });
            of.sum()
        };
        let corners = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)];
        let corners = corners.map(|(x, y)| Point::new(x, y));
        let least = corners.into_iter().map(covered).fold(f64::MAX, f64::min);
        let best = corners.into_iter().find(|at| covered(*at) <= least);
        best.unwrap_or_default()
    }

    /// What the user should be told about what is drawn.
    pub fn notes(&self) -> Vec<String> {
        let (width, height) = (self.size.0 as f64, self.size.1 as f64);
        let outside =
            |at: Point| !((0.0..=width).contains(&at.x) && (0.0..=height).contains(&at.y));
        let mut notes = Vec::new();
        if self.axes.as_ref().is_some_and(|axes| outside(axes.zero)) {
            let note = "The zero point is outside the picture, so the axes may not be seen.";
            notes.push(note.into());
        }
        let mut names = self.objects.iter().filter_map(|drawn| drawn.name.as_ref());
        if names.any(|name| name.has_boxes) {
            let note = "Some letters in the names are not in the font. Boxes stand for them.";
            notes.push(note.into());
        }
        if self.drawings.have_boxes() {
            let note = "Some letters in the drawings are not in the font. Boxes stand for them.";
            notes.push(note.into());
        }
        notes
    }

    /// Draw on a picture in RGBA, which is frame `index` of the clip. The frames have to
    /// come in order.
    pub fn draw(&mut self, picture: &mut [u8], index: usize, in_clip: f64) {
        // Drawing mixes colours, which goes wrong if they let anything through.
        for pixel in picture.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        self.go_on(index);
        let (width, height) = (self.size.0 as u32, self.size.1 as u32);
        let Some(mut on) = PixmapMut::from_bytes(picture, width, height) else {
            return;
        };
        let whole = Transform::identity();
        let paths = self.paths.as_ref();
        on.draw_pixmap(0, 0, paths, &PixmapPaint::default(), whole, None);
        let mut pen = Pen {
            on,
            unit: self.unit,
        };
        for drawn in &self.objects {
            let Some(mark) = drawn.object.marks.get(&index) else {
                continue;
            };
            let at = placed(mark.pixel, self.scale);
            let radius = (mark.radius * self.scale.x).max(LEAST_RING * self.unit);
            match drawn.object.block(index) {
                Some(block) => {
                    let corners = block.corners(mark.pixel).map(|c| placed(c, self.scale));
                    pen.box_of(&corners, self.film.ring);
                }
                None => pen.ring(at, radius, self.film.ring),
            }
            pen.cross(at);
            if let Some(name) = &drawn.name {
                pen.text(name, at + Point::new(radius, -radius));
            }
        }
        if let Some(axes) = &self.axes {
            pen.axes(axes);
        }
        self.drawings.draw(&mut pen, index);
        if self.film.words {
            let time = Line::new(&self.clock(in_clip), (LETTER_SIZE * self.unit) as f32);
            if let Some(time) = &time {
                pen.text(time, self.time_at);
            }
        }
    }

    /// Bring the paths up to this frame.
    fn go_on(&mut self, index: usize) {
        let (scale, range) = (self.scale, self.film.range);
        let used = self.film.project.range;
        let counts = |frame: usize| used.is_none_or(|used| used.uses(frame));
        let mut pen = Pen {
            on: self.paths.as_mut(),
            unit: self.unit,
        };
        for drawn in &mut self.objects {
            let Drawn { track, object, .. } = *drawn;
            let marks = object.marks.range(self.next..index + 1);
            for (&frame, mark) in marks.filter(|(frame, _)| range.uses(**frame)) {
                let at = placed(mark.pixel, scale);
                let is_joined = counts(frame) && !object.left_out.contains(&frame);
                if is_joined {
                    // Nobody knows where it went while it was not found.
                    let lost = |since: usize| object.missed.range(since..frame).any(|f| counts(*f));
                    let last = drawn.last.replace((frame, at));
                    if let Some((_, from)) = last.filter(|(since, _)| !lost(*since)) {
                        pen.lines(&[&[from, at]], 1.0, track.colour);
                        // The line has gone over it.
                        if let Some((since, _)) = last {
                            pen.point(track, from, kind(drawn, since, true));
                        }
                    }
                }
                pen.point(track, at, kind(drawn, frame, counts(frame)));
            }
        }
        self.next = self.next.max(index + 1);
    }

    /// Real time from the zero point, as in tables and graphs, with enough digits to
    /// tell frames apart.
    fn clock(&self, in_clip: f64) -> String {
        const QUICK: f64 = 500.0;
        let project = &self.film.project;
        let scale = project.time_scale();
        let digits = if project.clip.rate / scale > QUICK {
            5
        } else {
            3
        };
        let time = plain((in_clip - project.zero().time) * scale, digits);
        format!("t = {time} s")
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Used,
    /// Outside the part of the clip that is used.
    Unused,
    ToCheck,
}

fn kind(drawn: &Drawn, frame: usize, is_used: bool) -> Kind {
    if drawn.to_check.binary_search(&frame).is_ok() {
        Kind::ToCheck
    } else if is_used {
        Kind::Used
    } else {
        Kind::Unused
    }
}

fn placed(pixel: Point, scale: Point) -> Point {
    Point::new(pixel.x * scale.x, pixel.y * scale.y)
}

fn shortened(name: &str) -> String {
    let mut short: String = name.chars().take(LONGEST_NAME).collect();
    if short.len() < name.len() {
        short.push('…');
    }
    short
}

/// A number without a sign on nought.
fn plain(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    match text.strip_prefix('-') {
        Some(rest) if rest.chars().all(|c| matches!(c, '0' | '.')) => rest.into(),
        Some(rest) => format!("−{rest}"),
        None => text,
    }
}

pub struct Pen<'a> {
    on: PixmapMut<'a>,
    pub unit: f64,
}

impl Pen<'_> {
    /// Where an object was, with the shape, sizes and colours of the window.
    fn point(&mut self, track: &Track, at: Point, kind: Kind) {
        const EDGE: [u8; 4] = [255, 255, 255, 200];
        let fill = solid(track.colour);
        let (outer, inner, middle) = match kind {
            Kind::ToCheck => {
                // A hollow triangle, which no other point has.
                let corner = |turn: f64| at + way(turn) * (6.0 * self.unit);
                let corners = [-90.0, 30.0, 150.0].map(corner);
                for (width, colour) in [(4.0, EDGE), (2.0, fill)] {
                    self.stroke(&[&corners], true, width, colour);
                }
                return;
            }
            Kind::Used => (EDGE, fill, 2.4),
            Kind::Unused => (fill, solid(WHITE), 1.9),
        };
        self.shape(track.shape, at, 3.4, outer);
        self.shape(track.shape, at, middle, inner);
    }

    fn shape(&mut self, shape: Shape, at: Point, radius: f64, colour: [u8; 4]) {
        let place = |(x, y): (f64, f64)| at + Point::new(x, y) * (radius * self.unit);
        let across = |x: f64, y: f64| [place((-x, -y)), place((x, y))];
        let corners: &[(f64, f64)] = match shape {
            Shape::Circle => {
                let mut path = PathBuilder::new();
                let radius = (radius * self.unit) as f32;
                path.push_circle(at.x as f32, at.y as f32, radius);
                return self.fill(path, colour);
            }
            Shape::Cross | Shape::Plus => {
                let lines = match shape {
                    Shape::Cross => [across(0.9, 0.9), across(0.9, -0.9)],
                    _ => [across(1.2, 0.0), across(0.0, 1.2)],
                };
                let [a, b] = &lines;
                let line = Lines(&[a, b], false).path();
                return self.stroke_path(line, 0.8 * radius, colour, LineCap::Butt);
            }
            Shape::Diamond => &[(0.0, -1.2), (1.2, 0.0), (0.0, 1.2), (-1.2, 0.0)],
            Shape::Up => &[(0.0, -1.2), (1.1, 0.9), (-1.1, 0.9)],
            Shape::Down => &[(0.0, 1.2), (-1.1, -0.9), (1.1, -0.9)],
        };
        let corners: Vec<Point> = corners.iter().map(|corner| place(*corner)).collect();
        self.fill(Lines(&[&corners], true).path(), colour);
    }

    /// The rectangle followed in this frame.
    fn box_of(&mut self, corners: &[Point], colour: [u8; 3]) {
        self.stroke(&[corners], true, 4.0, DARK);
        self.stroke(&[corners], true, 2.0, solid(colour));
    }

    /// The circle followed in this frame.
    fn ring(&mut self, at: Point, radius: f64, colour: [u8; 3]) {
        for (width, colour) in [(4.0, DARK), (2.0, solid(colour))] {
            let mut path = PathBuilder::new();
            path.push_circle(at.x as f32, at.y as f32, radius as f32);
            self.stroke_path(path, width, colour, LineCap::Round);
        }
    }

    fn cross(&mut self, at: Point) {
        let arm = 5.0 * self.unit;
        let (across, down) = (Point::new(arm, 0.0), Point::new(0.0, arm));
        let cross: [&[Point]; 2] = [&[at - across, at + across], &[at - down, at + down]];
        self.lines(&cross, 1.0, WHITE);
    }

    fn axes(&mut self, axes: &Axes) {
        let unit = self.unit;
        for (way, _) in &axes.ways {
            let tip = axes.zero + *way * (AXIS_LENGTH * unit);
            let barb = |turn: f64| tip + way.rotated(turn) * (9.0 * unit);
            let head = [barb(2.6), tip, barb(-2.6)];
            self.lines(&[&[axes.zero, tip], &head], 1.5, WHITE);
        }
        for (way, name) in &axes.ways {
            let Some(name) = name else { continue };
            let middle = axes.zero + *way * ((AXIS_LENGTH + 13.0) * unit);
            let size = Point::new(
                f64::from(name.pixels.width()),
                f64::from(name.pixels.height()),
            );
            self.put(name, middle - size * 0.5);
        }
    }

    /// Lines through points, with a dark edge that shows on any picture.
    pub fn lines(&mut self, lines: &[&[Point]], width: f64, colour: [u8; 3]) {
        self.stroke(lines, false, width + 2.0, DARK);
        self.stroke(lines, false, width, solid(colour));
    }

    /// Text that begins at a place, moved if it would leave the picture.
    fn text(&mut self, line: &Line, at: Point) {
        let gap = GAP * self.unit;
        let (width, height) = (line.pixels.width(), line.pixels.height());
        let right = f64::from(self.on.width()) - gap - f64::from(width);
        let bottom = f64::from(self.on.height()) - gap - f64::from(height);
        let top = at.y - f64::from(line.above);
        // If there is no room at all the start matters most.
        let corner = Point::new(at.x.min(right).max(gap), top.min(bottom).max(gap));
        self.put(line, corner);
    }

    /// Put it down in whole pixels, so that its letters stay as they are.
    pub fn put(&mut self, line: &Line, corner: Point) {
        let (x, y) = (corner.x.round() as i32, corner.y.round() as i32);
        let (pixels, as_it_is) = (line.pixels.as_ref(), Transform::identity());
        (self.on).draw_pixmap(x, y, pixels, &PixmapPaint::default(), as_it_is, None);
    }

    /// Something dark under words.
    pub fn plate(&mut self, corner: Point, size: Point, strength: u8) {
        let (x, y) = (Point::new(size.x, 0.0), Point::new(0.0, size.y));
        let corners = [corner, corner + x, corner + size, corner + y];
        self.fill(Lines(&[&corners], true).path(), [0, 0, 0, strength]);
    }

    fn stroke(&mut self, lines: &[&[Point]], is_closed: bool, width: f64, colour: [u8; 4]) {
        let path = Lines(lines, is_closed).path();
        self.stroke_path(path, width, colour, LineCap::Round);
    }

    fn stroke_path(&mut self, path: PathBuilder, width: f64, colour: [u8; 4], cap: LineCap) {
        let stroke = Stroke {
            width: (width * self.unit) as f32,
            line_cap: cap,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        if let Some(path) = path.finish() {
            let as_it_is = Transform::identity();
            (self.on).stroke_path(&path, &paint(colour), &stroke, as_it_is, None);
        }
    }

    fn fill(&mut self, path: PathBuilder, colour: [u8; 4]) {
        if let Some(path) = path.finish() {
            let (rule, as_it_is) = (FillRule::Winding, Transform::identity());
            (self.on).fill_path(&path, &paint(colour), rule, as_it_is, None);
        }
    }
}

/// Lines through these points, and whether each goes back to its start.
struct Lines<'a>(&'a [&'a [Point]], bool);

impl Lines<'_> {
    fn path(&self) -> PathBuilder {
        let mut path = PathBuilder::new();
        for line in self.0 {
            for (n, at) in line.iter().enumerate() {
                match n {
                    0 => path.move_to(at.x as f32, at.y as f32),
                    _ => path.line_to(at.x as f32, at.y as f32),
                }
            }
            if self.1 {
                path.close();
            }
        }
        path
    }
}

const DARK: [u8; 4] = [0, 0, 0, 170];

fn solid([red, green, blue]: [u8; 3]) -> [u8; 4] {
    [red, green, blue, 255]
}

fn way(degrees: f64) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Point::new(cos, sin)
}

fn paint([red, green, blue, strength]: [u8; 4]) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(Color::from_rgba8(red, green, blue, strength));
    paint
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nought_has_no_sign() {
        assert_eq!(plain(-0.0001, 3), "0.000");
        assert_eq!(plain(-0.0006, 3), "−0.001");
        assert_eq!(plain(1.25, 3), "1.250");
    }

    #[test]
    fn a_long_name_is_cut() {
        assert_eq!(shortened("Ball"), "Ball");
        assert_eq!(shortened(&"é".repeat(41)), "é".repeat(40) + "…");
    }
}
