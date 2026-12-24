//! What is drawn on each picture. Sizes are for one 480 pixels high, and grow with it.

use super::letters::Letters;
use super::{Film, FilmError, Show};
use crate::geom::Point;
use crate::project::{Mark, Project, TrackedObject, Zero};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform,
};

const LETTER_SIZE: f32 = 16.0;
const AXIS_LENGTH: f64 = 58.0;
const LEAST_RING: f64 = 6.0;
/// Between things, and from the edge of the picture.
const GAP: f32 = 8.0;
const LONGEST_NAME: usize = 40;

const WHITE: [u8; 3] = [255; 3];
const GREY: [u8; 3] = [170; 3];
/// Colours that people who see few colours can tell apart (Okabe and Ito).
const OBJECTS: [[u8; 3]; 6] = [
    [0x56, 0xb4, 0xe9],
    [0xe6, 0x9f, 0x00],
    [0x00, 0x9e, 0x73],
    [0xf0, 0xe4, 0x42],
    [0xcc, 0x79, 0xa7],
    [0xd5, 0x5e, 0x00],
];

pub struct Overlay<'a> {
    project: &'a Project,
    show: Show,
    size: (usize, usize),
    /// Pixels of the picture for each pixel of the clip, across and down.
    scale: Point,
    /// Pixels for each unit that the sizes above are in.
    unit: f32,
    zero: Zero,
    axes: Option<Axes>,
    letters: Letters,
}

/// In pixels of the picture.
struct Axes {
    zero: Point,
    /// The way x and y go. Each is one unit long.
    ways: [(&'static str, Point); 2],
}

impl<'a> Overlay<'a> {
    pub fn new(film: &Film<'a>, size: (usize, usize)) -> Result<Self, FilmError> {
        let project = film.project;
        let (width, height) = (size.0 as f64, size.1 as f64);
        let scale = Point::new(
            width / film.video.width as f64,
            height / film.video.height as f64,
        );
        let zero = project.zero();
        let axes = film.show.axes.then(|| axes(project, zero, scale));
        Ok(Self {
            project,
            show: film.show,
            size,
            scale,
            unit: (width.min(height) / 480.0).max(0.75) as f32,
            zero,
            axes: axes.transpose()?,
            letters: Letters::new(),
        })
    }

    /// Seconds of real time from the zero point, as in tables and graphs.
    pub fn time(&self, in_clip: f64) -> f64 {
        (in_clip - self.zero.time) * self.project.time_scale()
    }

    /// What the user should be told about what is drawn.
    pub fn notes(&self) -> Vec<String> {
        let (width, height) = (self.size.0 as f64, self.size.1 as f64);
        let outside =
            |zero: Point| !((0.0..=width).contains(&zero.x) && (0.0..=height).contains(&zero.y));
        let mut notes = Vec::new();
        if self.axes.as_ref().is_some_and(|axes| outside(axes.zero)) {
            notes
                .push("The zero point is outside the picture, so the axes may not be seen.".into());
        }
        let names = || self.project.objects.iter().map(|object| &object.name);
        if self.show.labels && !names().all(|name| self.letters.have(name)) {
            let why = "There is no shape for some letters in the names. Each is drawn as a box.";
            notes.push(why.into());
        }
        notes
    }

    /// Draw on a picture in RGBA, which is frame `index` of the clip.
    pub fn draw(&self, picture: &mut [u8], index: usize, in_clip: f64) {
        // Drawing mixes colours, which goes wrong if they let anything through.
        for pixel in picture.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        let (width, height) = (self.size.0 as u32, self.size.1 as u32);
        let Some(on) = PixmapMut::from_bytes(picture, width, height) else {
            return;
        };
        let mut pen = Pen { on, overlay: self };
        if let Some(axes) = &self.axes {
            pen.axes(axes);
        }
        let objects = || self.project.objects.iter().zip(OBJECTS.into_iter().cycle());
        if self.show.trails {
            objects().for_each(|(object, colour)| pen.trail(object, index, colour));
        }
        for (object, colour) in objects() {
            if let Some(mark) = object.marks.get(&index) {
                pen.now(object, mark, object.left_out.contains(&index), colour);
            }
        }
        if self.show.labels {
            let text = format!("t = {} s", self.clock(in_clip));
            let size = f64::from(LETTER_SIZE * self.unit);
            pen.text(&text, Point::new(0.0, size), WHITE);
        }
    }

    /// The time in words, with enough digits to tell frames apart.
    fn clock(&self, in_clip: f64) -> String {
        const QUICK: f64 = 500.0;
        let quick = self.project.clip.rate / self.project.time_scale() > QUICK;
        plain(self.time(in_clip), if quick { 5 } else { 3 })
    }

    fn place(&self, pixel: Point) -> Point {
        Point::new(pixel.x * self.scale.x, pixel.y * self.scale.y)
    }
}

/// A number without a sign on nought.
pub fn plain(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    match text.strip_prefix('-') {
        Some(rest) if rest.chars().all(|c| matches!(c, '0' | '.')) => rest.into(),
        _ => text,
    }
}

/// The way each axis goes where it starts. A camera at a slant tilts them both.
fn axes(project: &Project, zero: Zero, scale: Point) -> Result<Axes, FilmError> {
    let mapping = project.mapping()?;
    let shown = |pixel: Point| Point::new(pixel.x * scale.x, pixel.y * scale.y);
    // About as long as a pixel.
    let beside = zero.place + Point::new(1.0, 0.0);
    let step = mapping.to_world(beside).length();
    let from = shown(zero.place);
    let way = |world: Point| {
        let along = shown(mapping.to_pixel(world)) - from;
        along * (1.0 / along.length())
    };
    Ok(Axes {
        zero: from,
        ways: [
            ("x", way(Point::new(step, 0.0))),
            ("y", way(Point::new(0.0, step))),
        ],
    })
}

struct Pen<'a> {
    on: PixmapMut<'a>,
    overlay: &'a Overlay<'a>,
}

impl Pen<'_> {
    fn axes(&mut self, axes: &Axes) {
        let unit = f64::from(self.overlay.unit);
        let arrow = |(_, way): (&str, Point)| {
            let tip = axes.zero + way * (AXIS_LENGTH * unit);
            let barb = |turn: f64| tip + way.rotated(turn) * (9.0 * unit);
            [vec![axes.zero, tip], vec![barb(2.6), tip, barb(-2.6)]]
        };
        let [x, y] = axes.ways.map(arrow);
        self.lines(&[&x[0], &x[1], &y[0], &y[1]], WHITE);
        if self.overlay.show.labels {
            for (name, way) in axes.ways {
                self.middle(name, axes.zero + way * ((AXIS_LENGTH + 12.0) * unit));
            }
        }
    }

    /// Where an object has been so far, as far as its marks are used.
    fn trail(&mut self, object: &TrackedObject, until: usize, colour: [u8; 3]) {
        let range = self.overlay.project.range;
        let used = |frame: usize| {
            range.is_none_or(|range| range.uses(frame)) && !object.left_out.contains(&frame)
        };
        let mut runs: Vec<Vec<Point>> = Vec::new();
        let mut last = None;
        for (&frame, mark) in object.marks.range(..=until).filter(|(f, _)| used(**f)) {
            // Nobody knows where it went while it was out of sight.
            let lost = |since: usize| object.missed.range(since..frame).any(|f| used(*f));
            if last.is_none_or(lost) {
                runs.push(Vec::new());
            }
            last = Some(frame);
            if let Some(run) = runs.last_mut() {
                run.push(self.overlay.place(mark.pixel));
            }
        }
        let runs: Vec<&[Point]> = runs.iter().map(Vec::as_slice).collect();
        self.lines(&runs, colour);
        let mut dots = PathBuilder::new();
        for at in runs.concat() {
            dots.push_circle(at.x as f32, at.y as f32, 2.4 * self.overlay.unit);
        }
        self.fill(dots.finish(), colour);
    }

    /// The object in this frame.
    fn now(&mut self, object: &TrackedObject, mark: &Mark, left_out: bool, colour: [u8; 3]) {
        let Overlay {
            unit, show, scale, ..
        } = *self.overlay;
        let at = self.overlay.place(mark.pixel);
        let radius = (mark.radius * scale.x).max(LEAST_RING * f64::from(unit));
        let colour = if left_out { GREY } else { colour };
        if show.marks {
            let (x, y, arm) = (at.x as f32, at.y as f32, 3.0 * unit);
            // In one piece, or the edge of the cross would cover part of a small ring.
            let mut path = PathBuilder::new();
            path.push_circle(x, y, radius as f32);
            path.move_to(x - arm, y);
            path.line_to(x + arm, y);
            path.move_to(x, y - arm);
            path.line_to(x, y + arm);
            self.outline(path.finish(), colour);
        }
        if show.labels {
            let mut name: String = object.name.chars().take(LONGEST_NAME).collect();
            if name.len() < object.name.len() {
                name.push('…');
            }
            if left_out {
                name += " (left out)";
            }
            let beside = Point::new(radius, -radius) + Point::new(1.0, -1.0) * f64::from(unit);
            self.text(&name, at + beside, colour);
        }
    }

    /// Lines through points, with a dark edge that shows on any picture.
    fn lines(&mut self, lines: &[&[Point]], colour: [u8; 3]) {
        let mut path = PathBuilder::new();
        for line in lines {
            for (n, at) in line.iter().enumerate() {
                match n {
                    0 => path.move_to(at.x as f32, at.y as f32),
                    _ => path.line_to(at.x as f32, at.y as f32),
                }
            }
        }
        self.outline(path.finish(), colour);
    }

    fn outline(&mut self, path: Option<Path>, colour: [u8; 3]) {
        self.stroke(path.as_ref(), 4.0, dark());
        self.stroke(path.as_ref(), 2.0, solid(colour));
    }

    /// One line of text that starts at a place, moved if it would leave the picture.
    fn text(&mut self, text: &str, at: Point, colour: [u8; 3]) {
        let unit = self.overlay.unit;
        let line = self.overlay.letters.line(text, LETTER_SIZE * unit);
        let (width, height) = (self.overlay.size.0 as f32, self.overlay.size.1 as f32);
        let gap = GAP * unit;
        // If there is no room at all the start matters most.
        let x = (at.x as f32).min(width - gap - line.width).max(gap);
        let y = (at.y as f32)
            .min(height - gap)
            .max(gap + 0.75 * LETTER_SIZE * unit);
        self.letters(line.path, x, y, colour);
    }

    /// One letter with its middle at a place.
    fn middle(&mut self, letter: &str, at: Point) {
        let line = (self.overlay.letters).line(letter, LETTER_SIZE * self.overlay.unit);
        let Some(bounds) = line.path.as_ref().map(Path::bounds) else {
            return;
        };
        let x = at.x as f32 - (bounds.left() + bounds.right()) / 2.0;
        let y = at.y as f32 - (bounds.top() + bounds.bottom()) / 2.0;
        self.letters(line.path, x, y, WHITE);
    }

    fn letters(&mut self, path: Option<Path>, x: f32, y: f32, colour: [u8; 3]) {
        let path = path.and_then(|path| path.transform(Transform::from_translate(x, y)));
        self.stroke(path.as_ref(), 3.5, dark());
        // The letters are thin.
        self.stroke(path.as_ref(), 0.4, solid(colour));
        self.fill(path, colour);
    }

    fn stroke(&mut self, path: Option<&Path>, width: f32, paint: Paint) {
        let stroke = Stroke {
            width: width * self.overlay.unit,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        if let Some(path) = path {
            (self.on).stroke_path(path, &paint, &stroke, Transform::identity(), None);
        }
    }

    fn fill(&mut self, path: Option<Path>, colour: [u8; 3]) {
        if let Some(path) = path {
            let transform = Transform::identity();
            (self.on).fill_path(&path, &solid(colour), FillRule::Winding, transform, None);
        }
    }
}

fn solid([red, green, blue]: [u8; 3]) -> Paint<'static> {
    paint(Color::from_rgba8(red, green, blue, 255))
}

fn dark() -> Paint<'static> {
    paint(Color::from_rgba8(0, 0, 0, 170))
}

fn paint(colour: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(colour);
    paint
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nought_has_no_sign() {
        assert_eq!(plain(-0.0001, 3), "0.000");
        assert_eq!(plain(-0.0006, 3), "-0.001");
        assert_eq!(plain(1.25, 3), "1.250");
    }
}
