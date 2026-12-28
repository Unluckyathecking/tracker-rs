//! What is drawn on each picture. Sizes are for one 480 pixels high, and grow with it.

use super::drawings::Drawings;
use super::letters::Line;
use super::{Film, Shape, Track};
use crate::geom::Point;
use crate::project::TrackedObject;
use crate::trail::{Label, Reach, Room, Trail, Wish, is_broken, pieces};
use crate::video::Video;
use resvg::tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, PixmapMut, PixmapPaint, Stroke,
    Transform,
};
use std::collections::HashMap;

const LETTER_SIZE: f64 = 16.0;
const AXIS_LENGTH: f64 = 58.0;
const LEAST_RING: f64 = 6.0;
/// Around text, up to the edge of the picture.
const GAP: f64 = 8.0;
const LONGEST_NAME: usize = 40;
/// Of the labels of points.
const SMALL_LETTERS: f64 = 12.0;
/// Between a point and its label.
const BESIDE: f64 = 7.0;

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
    axes: Option<Axes>,
    drawings: Drawings<'a>,
    /// The corner of the picture that the time stands in.
    time_at: Point,
    /// Labels beside points that stay, once their places are known, and the room they leave.
    lasting: Option<(Vec<Placed>, Room)>,
    /// Every label drawn so far, by what it says. Letters take long to draw.
    labels: HashMap<String, Option<Line>>,
}

/// A label that there is room for.
#[derive(Clone)]
struct Placed {
    /// The first frame that has it.
    from: usize,
    text: String,
    corner: Point,
}

/// An object, and how far its path has been drawn.
struct Drawn<'a> {
    track: &'a Track,
    object: &'a TrackedObject,
    to_check: Vec<usize>,
    name: Option<Line>,
    /// The size of its labels, if it has any.
    size: Option<Point>,
    /// The first frame whose marks are not on the paths yet.
    next: usize,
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
                // Its labels say enough, and would be under it.
                name: line(&shortened(&track.name)).filter(|_| labels(track).is_none()),
                size: None,
                next: film.range.start,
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
            // They were set in one frame, and stand elsewhere in the others.
            axes: (film.axes && project.moving_camera().is_none()).then_some(axes),
            drawings: Drawings::new(film, Point::new(width, height), scale),
            time_at: Point::default(),
            lasting: None,
            labels: HashMap::new(),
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
        if self.film.project.moving_camera().is_some() {
            let note = "The camera moved. The path is drawn as it went across the picture, and \
                        the axes are left out.";
            notes.push(note.into());
        }
        let mut tracks = self.objects.iter().map(|drawn| drawn.track);
        let has_boxes = |name: &str| Line::new(name, 1.0).is_some_and(|line| line.has_boxes);
        if self.film.words && tracks.any(|track| has_boxes(&shortened(&track.name))) {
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
        let labels = self.labels_at(index);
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
            self.passing(&mut pen, drawn, index);
        }
        for Placed { text, corner, .. } in &labels {
            if let Some(Some(line)) = self.labels.get(text) {
                pen.put(line, *corner);
            }
        }
        for drawn in &self.objects {
            let Some(mark) = drawn.object.marks.get(&index) else {
                continue;
            };
            // As a place to check is drawn, so is what it is about.
            let is_hidden = reach(drawn.track) == Reach::Nothing;
            if is_hidden && !drawn.is_to_check(index) {
                continue;
            }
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
            let reach = reach(track);
            let to = match reach {
                Reach::Whole => range.end.max(index),
                _ => index,
            };
            if !reach.is_lasting() {
                continue;
            }
            let marks = object.marks.range(drawn.next..(to + 1).max(drawn.next));
            for (&frame, mark) in marks.filter(|(frame, _)| range.uses(**frame)) {
                let at = placed(mark.pixel, scale);
                let is_joined = track.trail.is_none_or(|trail| trail.is_joined)
                    && counts(frame)
                    && !object.left_out.contains(&frame);
                if is_joined {
                    let last = drawn.last.replace((frame, at));
                    let last = last.filter(|(since, _)| !is_broken(object, used, *since, frame));
                    if let Some((since, from)) = last {
                        pen.lines(&[&[from, at]], 1.0, track.colour);
                        // The line has gone over it.
                        pen.point(track, from, kind(drawn, since, true));
                    }
                }
                pen.point(track, at, kind(drawn, frame, counts(frame)));
            }
            drawn.next = drawn.next.max(to + 1);
        }
    }

    /// Draw the points that go again, for the frame on show.
    fn passing(&self, pen: &mut Pen<'_>, drawn: &Drawn<'_>, index: usize) {
        let Drawn { track, object, .. } = *drawn;
        let reach = reach(track);
        let (used, range) = (self.film.project.range, self.film.range);
        let frames = reach.frames(&object.marks, index);
        // A place to check is there in its own frame, whatever was chosen.
        let frames = frames.or_else(|| drawn.is_to_check(index).then_some(index..=index));
        let Some(frames) = frames.filter(|_| !reach.is_lasting()) else {
            return;
        };
        let place = |frame: &usize| placed(object.marks[frame].pixel, self.scale);
        if track.trail.is_some_and(|trail| trail.is_joined) {
            for mut piece in pieces(object, used, frames.clone()) {
                piece.retain(|frame| range.uses(*frame));
                let piece: Vec<Point> = piece.iter().map(place).collect();
                pen.lines(&[&piece], 1.0, track.colour);
            }
        }
        let frames = object.marks.range(frames).map(|(frame, _)| frame);
        for frame in frames.filter(|frame| range.uses(**frame)) {
            let is_used = used.is_none_or(|used| used.uses(*frame));
            pen.point(track, place(frame), kind(drawn, *frame, is_used));
        }
    }

    /// The labels to draw for the frame on show.
    fn labels_at(&mut self, index: usize) -> Vec<Placed> {
        if !(self.film.words
            && self
                .objects
                .iter()
                .any(|drawn| labels(drawn.track).is_some()))
        {
            return Vec::new();
        }
        if self.lasting.is_none() {
            // Those that stay have to know of the whole track, or they would move about.
            for n in 0..self.objects.len() {
                self.objects[n].size = self.largest(&self.objects[n]);
            }
            let mut room = self.room();
            let end = self.film.range.end;
            let placed = self.place(&mut room, end, true);
            self.lasting = Some((placed, room));
        }
        let (lasting, room) = self.lasting.as_ref().expect("it has just been made");
        let has_come = |placed: &&Placed| placed.from <= index;
        let mut all: Vec<Placed> = lasting.iter().filter(has_come).cloned().collect();
        let mut room = room.clone();
        all.extend(self.place(&mut room, index, false));
        for Placed { text, .. } in &all {
            if !self.labels.contains_key(text) {
                let line = Line::new(text, self.letters());
                self.labels.insert(text.clone(), line);
            }
        }
        all
    }

    fn letters(&self) -> f32 {
        (SMALL_LETTERS * self.unit) as f32
    }

    /// What a label beside the point of this frame says.
    fn label(&self, track: &Track, what: Label, frame: usize, in_clip: f64) -> String {
        match what {
            Label::Name => shortened(&track.name),
            Label::Frame => frame.to_string(),
            // As in the window, pictures that have no times yet are told by their number.
            Label::Time if self.film.project.has_times().is_err() => format!("frame {frame}"),
            Label::Time => self.time(in_clip),
        }
    }

    /// Enough for every label of an object. The first and the last have the most digits.
    fn largest(&self, drawn: &Drawn<'_>) -> Option<Point> {
        let what = labels(drawn.track)?;
        let marks = &drawn.object.marks;
        let ends = [marks.first_key_value()?, marks.last_key_value()?];
        let sizes = ends.map(|(frame, mark)| {
            let text = self.label(drawn.track, what, *frame, mark.time);
            let line = Line::new(&text, self.letters());
            line.map_or(Point::default(), |line| {
                let (width, height) = (line.pixels.width(), line.pixels.height());
                Point::new(f64::from(width), f64::from(height))
            })
        });
        let [a, b] = sizes;
        Some(Point::new(a.x.max(b.x), a.y.max(b.y)))
    }

    /// The picture without labels, and what they should not cover.
    fn room(&self) -> Room {
        let size = Point::new(self.size.0 as f64, self.size.1 as f64);
        let sizes = self.objects.iter().filter_map(|drawn| drawn.size);
        let largest = sizes.fold(Point::default(), |a, b| {
            Point::new(a.x.max(b.x), a.y.max(b.y))
        });
        let mut room = Room::new(size, largest, BESIDE * self.unit);
        for drawn in &self.objects {
            let is_lasting = reach(drawn.track).is_lasting();
            let marks = drawn.object.marks.iter();
            for (frame, mark) in marks.filter(|(frame, _)| self.film.range.uses(**frame)) {
                let at = placed(mark.pixel, self.scale);
                if drawn.is_to_check(*frame) {
                    room.keep_free(at);
                } else if is_lasting {
                    room.avoid(at);
                }
            }
        }
        room
    }

    /// Find places for the labels of the tracks whose points stay, or of the others.
    fn place(&self, room: &mut Room, index: usize, is_lasting: bool) -> Vec<Placed> {
        for drawn in self.objects.iter().filter(|_| !is_lasting) {
            let marks = &drawn.object.marks;
            let reach = reach(drawn.track);
            let frames = reach.frames(marks, index).filter(|_| !reach.is_lasting());
            for (_, mark) in frames.into_iter().flat_map(|frames| marks.range(frames)) {
                room.avoid(placed(mark.pixel, self.scale));
            }
            if let Some(mark) = marks.get(&index) {
                let radius = (mark.radius * self.scale.x).max(LEAST_RING * self.unit);
                room.ring(placed(mark.pixel, self.scale), radius);
            }
        }
        let (mut wishes, mut texts) = (Vec::new(), Vec::new());
        for drawn in &self.objects {
            let (track, object) = (drawn.track, drawn.object);
            let (Some(trail), Some(size)) = (track.trail, drawn.size) else {
                continue;
            };
            let (Some(what), true) = (labels(track), trail.reach.is_lasting() == is_lasting) else {
                continue;
            };
            let Some(frames) = trail.reach.frames(&object.marks, index) else {
                continue;
            };
            let labelled = trail.labelled(object, self.film.project.range, frames);
            let labelled = labelled.into_iter();
            for (frame, order) in labelled.filter(|(frame, _)| self.film.range.uses(*frame)) {
                let mark = &object.marks[&frame];
                let at = placed(mark.pixel, self.scale);
                wishes.push(Wish { at, size, order });
                let from = match trail.reach {
                    Reach::Whole => 0,
                    _ => frame,
                };
                texts.push((from, self.label(track, what, frame, mark.time)));
            }
        }
        let corners = room.place(&wishes).into_iter().zip(texts);
        let placed = corners.filter_map(|(corner, (from, text))| {
            Some(Placed {
                from,
                text,
                corner: corner?,
            })
        });
        placed.collect()
    }

    /// What stands in the corner. Pictures have no times until the user has typed them.
    fn clock(&self, in_clip: f64) -> String {
        match self.film.project.has_times() {
            Ok(()) => format!("t = {}", self.time(in_clip)),
            Err(_) => String::new(),
        }
    }

    /// Real time from the zero point, as the window says it.
    fn time(&self, in_clip: f64) -> String {
        let project = &self.film.project;
        project.time_in_words((in_clip - project.zero().time) * project.time_scale())
    }
}

impl Drawn<'_> {
    fn is_to_check(&self, frame: usize) -> bool {
        self.to_check.binary_search(&frame).is_ok()
    }
}

fn reach(track: &Track) -> Reach {
    track.trail.map_or(Reach::UpToNow, |trail| trail.reach)
}

fn labels(track: &Track) -> Option<Label> {
    let Trail { labels, .. } = track.trail?;
    labels.map(|labels| labels.what)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Used,
    /// Outside the part of the clip that is used.
    Unused,
    ToCheck,
}

fn kind(drawn: &Drawn, frame: usize, is_used: bool) -> Kind {
    if drawn.is_to_check(frame) {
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
    fn a_long_name_is_cut() {
        assert_eq!(shortened("Ball"), "Ball");
        assert_eq!(shortened(&"é".repeat(41)), "é".repeat(40) + "…");
    }
}
