//! The line that joins the points of a track, and the labels beside them.

use super::looks;
use super::objects::short_name;
use super::to_check::sign;
use super::view::View;
use crate::model::{Listed, Session};
use eframe::egui::{
    Color32, FontId, Galley, Painter, Rect, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::ops::RangeInclusive;
use std::sync::Arc;
use tracker_core::geom::Point;
use tracker_core::project::Mark;
use tracker_core::trail::{Label, Reach, Room, Trail, Wish, pieces};

const LETTERS: f32 = 12.0;
/// Around the letters of a label.
const EDGE: Vec2 = vec2(4.0, 1.0);
/// Between a point and its label.
const GAP: f64 = 7.0;

/// Join the points of these frames. The colour is that of the object. The line is only a thin
/// one where a click means something. If the camera moved, each point is where that place is in
/// the frame on show.
pub fn line(
    painter: &Painter,
    session: &Session,
    object: &Listed,
    frames: RangeInclusive<usize>,
    (view, now): (View, usize),
    (colour, takes_clicks): (Color32, bool),
) {
    let project = session.project();
    let object = &project.objects[object.place];
    for piece in pieces(object, project.range, frames) {
        let place = |frame: &usize| session.seen_in(object.marks[frame].pixel, *frame, now);
        let places = piece.iter().filter_map(place);
        let places: Vec<_> = places.map(|at| view.to_screen(at)).collect();
        if !takes_clicks {
            let edge = Stroke::new(3.0, Color32::from_black_alpha(170));
            painter.add(Shape::line(places.clone(), edge));
        }
        painter.add(Shape::line(places, Stroke::new(1.0, colour)));
    }
}

/// Where it is said of which objects some places to check are not drawn. No choice may hide
/// that there are any.
struct Notice {
    size: Vec2,
    /// The corner of the picture that has the fewest points, so that it is not in the way.
    is_right: bool,
    is_low: bool,
}

/// More rows would hide much of the picture.
const ROWS: usize = 3;
/// The sign in front of each row.
const SIGN: f32 = 18.0;

impl Notice {
    /// Room for as much as there may be to say in any frame, so that it stays where it is
    /// while the clip plays. None if the tracks hide nothing.
    fn new(painter: &Painter, session: &Session, view: View) -> Option<Self> {
        let project = session.project();
        let mut texts = Vec::new();
        for (object, _) in session.marks() {
            let count = project.to_check(object.place).len();
            if count > 0 && session.trail(object).reach != Reach::Whole {
                texts.push(to_check(session, object, count));
            }
        }
        if texts.len() > ROWS {
            texts.push(others_to_check(texts.len()));
        }
        let rows = texts.len().min(ROWS);
        let sizes = texts.into_iter().map(|text| row(painter, text, 1.0).size());
        let largest = sizes.reduce(Vec2::max)?;
        let size = vec2(
            largest.x + SIGN + 6.0,
            rows as f32 * (largest.y + 6.0) - 2.0,
        );
        let corners = [(false, true), (true, true), (false, false), (true, false)];
        let notices = corners.map(|(is_right, is_low)| Self {
            size,
            is_right,
            is_low,
        });
        let hides = |notice: &Self| {
            let covered = notice.rect(view).expand(8.0);
            let marks = session.marks().flat_map(|(_, marks)| marks.values());
            marks
                .filter(|mark| covered.contains(view.to_screen(mark.pixel)))
                .count()
        };
        notices.into_iter().min_by_key(hides)
    }

    fn rect(&self, view: View) -> Rect {
        let room = view.rect.shrink(3.0);
        let x = match self.is_right {
            true => room.right() - self.size.x,
            false => room.left(),
        };
        let y = match self.is_low {
            true => room.bottom() - self.size.y,
            false => room.top(),
        };
        Rect::from_min_size(pos2(x, y), self.size)
    }
}

fn to_check(session: &Session, object: &Listed, count: usize) -> String {
    match session.has_several() {
        true => format!("{}: {count} to check", short_name(&object.name)),
        false => format!("{count} to check"),
    }
}

fn others_to_check(objects: usize) -> String {
    format!("{objects} more objects to check")
}

fn row(painter: &Painter, text: String, strength: f32) -> Arc<Galley> {
    let white = Color32::WHITE.gamma_multiply(strength);
    painter.layout_no_wrap(text, FontId::proportional(13.0), white)
}

/// Say of which objects some places to check are not drawn now. It is fainter where a click
/// means something.
pub fn out_of_sight(
    ui: &Ui,
    painter: &Painter,
    session: &Session,
    view: View,
    now: usize,
    takes_clicks: bool,
) {
    let strength = if takes_clicks { 0.5 } else { 1.0 };
    let objects = session.marks().filter_map(|(object, _)| {
        let count = session.checks_out_of_sight(object, now)?;
        Some((object, count))
    });
    let mut objects: Vec<_> = objects.collect();
    if objects.is_empty() {
        return;
    }
    let Some(notice) = Notice::new(painter, session, view) else {
        return;
    };
    // The one that is chosen comes first.
    objects.reverse();
    let rows = objects.iter().take(ROWS);
    let rows = rows.map(|(object, count)| (object.look, to_check(session, object, *count)));
    let mut rows: Vec<_> = rows.collect();
    if let Some((_, text)) = rows.last_mut().filter(|_| objects.len() > ROWS) {
        *text = others_to_check(objects.len() + 1 - ROWS);
    }
    let rows = rows.into_iter();
    let rows: Vec<_> = rows
        .map(|(look, text)| (look, row(painter, text, strength)))
        .collect();
    let room = notice.rect(view);
    let height: f32 = rows.iter().map(|(_, text)| text.size().y + 6.0).sum();
    let mut top = match notice.is_low {
        true => room.bottom() + 2.0 - height,
        false => room.top(),
    };
    let white = Color32::WHITE.gamma_multiply(strength);
    for (look, text) in rows {
        let size = text.size() + vec2(SIGN + 6.0, 4.0);
        let left = match notice.is_right {
            true => room.right() - size.x,
            false => room.left(),
        };
        let plate = Rect::from_min_size(pos2(left, top), size);
        let dark = Color32::from_black_alpha(190).gamma_multiply(strength);
        painter.rect_filled(plate, 4.0, dark);
        let at = pos2(left + 0.5 * SIGN + 1.0, plate.center().y + 1.0);
        let colour = looks::colour(ui, look).gamma_multiply(strength);
        // As the points have them, with an edge that shows on the plate.
        sign(painter, at, 5.0, Stroke::new(3.0, white));
        sign(painter, at, 5.0, Stroke::new(1.5, colour));
        painter.galley(plate.min + vec2(SIGN + 2.0, 2.0), text, white);
        top = plate.bottom() + 2.0;
    }
}

/// The labels on show. Finding room for them takes too long to do again for each picture that
/// is drawn, so their places are kept until something changes.
#[derive(Default)]
pub struct Beside {
    made_for: Option<MadeFor>,
    /// Those of tracks whose points stay, over the whole of each track. Or they would jump
    /// about while the clip plays.
    lasting: Vec<One>,
    /// What room they leave.
    room: Option<Room>,
    /// Those of the other tracks, and the frame that they are for.
    passing: (usize, Vec<One>),
    /// The labels drawn for each object, by its number, and all that were asked for.
    counts: Vec<(u32, usize, usize)>,
}

#[derive(Clone, PartialEq)]
struct MadeFor {
    revision: u64,
    rect: Rect,
    /// The frame on show, if the camera moved. All places are elsewhere in the next one.
    now: Option<usize>,
    trails: Vec<(u32, Trail)>,
}

/// A label that was asked for.
struct One {
    object: u32,
    look: usize,
    /// The first frame that has it.
    from: usize,
    /// Where it is and what it says, if there is room.
    placed: Option<(Rect, String)>,
}

impl Beside {
    /// There are to be none now.
    pub fn clear(&mut self) {
        self.counts.clear();
    }

    pub fn count(&self, number: u32) -> Option<(usize, usize)> {
        let counts = self.counts.iter();
        let mut own = counts.filter(|(object, ..)| *object == number);
        own.next().map(|(_, drawn, all)| (*drawn, *all))
    }

    pub fn show(&mut self, ui: &Ui, painter: &Painter, session: &Session, view: View, now: usize) {
        self.counts.clear();
        let labelled: Vec<Labelled> = session
            .marks()
            .filter_map(|(object, _)| Labelled::new(painter, session, object))
            .collect();
        if labelled.is_empty() {
            return;
        }
        let trails = session.marks();
        let trails = trails.map(|(object, _)| (object.number, session.trail(object)));
        let made_for = MadeFor {
            revision: session.revision(),
            rect: view.rect,
            now: session.camera_motion().map(|_| now),
            trails: trails.collect(),
        };
        if self.made_for.as_ref() != Some(&made_for) || self.room.is_none() {
            let mut room = room(painter, session, &labelled, (view, now));
            self.lasting = place(&mut room, session, &labelled, (view, now), true);
            let passing = place(&mut room.clone(), session, &labelled, (view, now), false);
            self.passing = (now, passing);
            self.room = Some(room);
            self.made_for = Some(made_for);
        } else if self.passing.0 != now
            && let Some(room) = &self.room
        {
            let placed = place(&mut room.clone(), session, &labelled, (view, now), false);
            self.passing = (now, placed);
        }
        self.counts = labelled
            .iter()
            .map(|one| (one.object.number, 0, 0))
            .collect();
        let lasting = self.lasting.iter().filter(|one| one.from <= now);
        for one in lasting.chain(&self.passing.1) {
            let mut counts = self.counts.iter_mut();
            if let Some((_, drawn, all)) = counts.find(|(object, ..)| *object == one.object) {
                *all += 1;
                *drawn += usize::from(one.placed.is_some());
            }
            if let Some((rect, text)) = &one.placed {
                let edge = Stroke::new(1.0, looks::colour(ui, one.look));
                painter.rect_filled(*rect, 3.0, Color32::from_black_alpha(190));
                painter.rect_stroke(*rect, 3.0, edge, StrokeKind::Inside);
                let text = painter.layout_no_wrap(text.clone(), font(), Color32::WHITE);
                let corner = rect.center() - text.size() / 2.0;
                painter.galley(corner, text, Color32::WHITE);
            }
        }
    }
}

fn font() -> FontId {
    FontId::proportional(LETTERS)
}

/// An object whose points have labels.
struct Labelled<'a> {
    object: &'a Listed,
    trail: Trail,
    what: Label,
    /// Enough for each of its labels.
    size: Vec2,
}

impl<'a> Labelled<'a> {
    fn new(painter: &Painter, session: &Session, object: &'a Listed) -> Option<Self> {
        let trail = session.trail(object);
        let what = trail.labels?.what;
        let marks = &session.project().objects[object.place].marks;
        // The first and the last have the most digits.
        let ends = [marks.first_key_value()?.0, marks.last_key_value()?.0];
        let sizes = ends.map(|frame| {
            let text = says(session, object, what, *frame);
            let text = painter.layout_no_wrap(text, font(), Color32::WHITE);
            text.size() + 2.0 * EDGE
        });
        Some(Self {
            object,
            trail,
            what,
            size: sizes[0].max(sizes[1]).ceil(),
        })
    }
}

fn says(session: &Session, object: &Listed, what: Label, frame: usize) -> String {
    match what {
        Label::Name => short_name(&object.name),
        Label::Frame => frame.to_string(),
        Label::Time => session.clock(frame),
    }
}

/// Where the place of a mark is, from the corner of the picture. None if the camera moved, and
/// nobody knows where that place is now.
fn from_corner(
    session: &Session,
    (view, now): (View, usize),
    (frame, mark): (&usize, &Mark),
) -> Option<Point> {
    let at = session.seen_in(mark.pixel, *frame, now)?;
    let at = view.to_screen(at) - view.rect.min;
    Some(Point::new(f64::from(at.x), f64::from(at.y)))
}

fn point(size: Vec2) -> Point {
    Point::new(f64::from(size.x), f64::from(size.y))
}

/// The picture without labels, and what they should not cover.
fn room(
    painter: &Painter,
    session: &Session,
    labelled: &[Labelled<'_>],
    (view, now): (View, usize),
) -> Room {
    let sizes = labelled.iter().map(|one| one.size);
    let largest = sizes.fold(Vec2::ZERO, Vec2::max);
    let mut room = Room::new(point(view.rect.size()), point(largest), GAP);
    if let Some(notice) = Notice::new(painter, session, view) {
        let rect = notice.rect(view);
        room.reserve(point(rect.min - view.rect.min), point(rect.size()));
    }
    for (object, marks) in session.marks() {
        let is_lasting = session.trail(object).reach.is_lasting();
        let to_check = session.project().to_check(object.place);
        for (frame, mark) in marks {
            let Some(at) = from_corner(session, (view, now), (frame, mark)) else {
                continue;
            };
            if to_check.binary_search(frame).is_ok() {
                room.keep_free(at);
            } else if is_lasting {
                room.avoid(at);
            }
        }
    }
    room
}

/// Find places for the labels of the tracks whose points stay, or else for those of the
/// others in this frame.
fn place(
    room: &mut Room,
    session: &Session,
    labelled: &[Labelled<'_>],
    (view, now): (View, usize),
    is_lasting: bool,
) -> Vec<One> {
    if !is_lasting {
        for (object, marks) in session.marks() {
            let reach = session.trail(object).reach;
            let frames = reach.frames(marks, now).filter(|_| !reach.is_lasting());
            let marked = frames.into_iter().flat_map(|frames| marks.range(frames));
            for at in marked.filter_map(|mark| from_corner(session, (view, now), mark)) {
                room.avoid(at);
            }
            let own = marks.get(&now).map(|mark| (&now, mark));
            let at = own.and_then(|own| from_corner(session, (view, now), own));
            if let Some(((_, mark), at)) = own.zip(at) {
                let radius = (mark.radius as f32 * view.scale).max(6.0);
                room.ring(at, f64::from(radius));
            }
        }
    }
    let (mut wishes, mut from) = (Vec::new(), Vec::new());
    for one in labelled {
        let reach = one.trail.reach;
        if reach.is_lasting() != is_lasting {
            continue;
        }
        let object = &session.project().objects[one.object.place];
        let frames = reach.frames(&object.marks, if is_lasting { usize::MAX } else { now });
        let Some(frames) = frames else { continue };
        for (frame, order) in one.trail.labelled(object, session.project().range, frames) {
            let mark = (&frame, &object.marks[&frame]);
            let Some(at) = from_corner(session, (view, now), mark) else {
                continue;
            };
            wishes.push(Wish {
                at,
                size: point(one.size),
                order,
            });
            from.push((one, frame));
        }
    }
    let corners = room.place(&wishes).into_iter().zip(from);
    let placed = corners.map(|(corner, (one, frame))| One {
        object: one.object.number,
        look: one.object.look,
        from: match one.trail.reach {
            Reach::Whole => 0,
            _ => frame,
        },
        placed: corner.map(|corner| {
            let min = view.rect.min + pos2(corner.x as f32, corner.y as f32).to_vec2();
            let text = says(session, one.object, one.what, frame);
            (Rect::from_min_size(min, one.size), text)
        }),
    });
    placed.collect()
}
