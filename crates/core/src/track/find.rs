//! Finding the object under a click, or saying that it is unclear.

use super::crop::{Crop, Region};
use super::outline::{Clicked, MEASURED, Outline, closed};
use super::shape::{Block, Shape};
use super::view::Pose;
use crate::geom::Point;
use crate::image::Yuv;

/// What to follow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Object {
    pub centre: Point,
    pub radius: f64,
    /// Plane it stands out in: 0 for brightness, 1 and 2 for colour.
    pub plane: usize,
}

/// What a click seems to be on.
#[derive(Clone, Debug, PartialEq)]
pub enum Guess {
    /// Only one thing there has a clear outline.
    Clear(Object),
    /// Any of these, clearest first, such as a ball and the board behind it. One
    /// picture cannot say which was meant, so ask. The click can also have just missed
    /// one of them, such as a ball whose shadow it is on. A single one does not look like
    /// the place clicked, so that could be something else in front of it.
    Unclear(Vec<Object>),
    /// Only one thing there has a clear outline, but its middle is far from the click. Ask
    /// whether it was meant.
    Far(Object),
    /// Nothing there has an outline that goes all the way round.
    Nothing,
}

pub const MIN_RADIUS: f64 = 4.0;
pub const MAX_RADIUS: f64 = 200.0;

/// Weakest outline worth trusting, in grey levels.
pub const FAINT: f64 = 12.0;

/// Colour planes have half the detail, so they must stand out this much more.
const COLOUR_MARGIN: f64 = 2.0;

/// An outline that owes its edge to a clearer one competes only if it is no more than
/// this many times weaker.
const CLEARLY: f64 = 2.0;

/// Most choices to offer.
const CHOICES: usize = 3;

/// How far from a click the middle of what was clicked may be, as a share of the picture's
/// diagonal, since a large picture is shown smaller. A hand on a mouse is off by some pixels
/// of the screen. An outline further off belongs to something else more often than not, such
/// as the apparatus around a small ball. Chosen, not measured on people.
const AIM: f64 = 0.01;

/// The same as a share of the radius. The nearer of the two counts, which is this one for a
/// ball of less than about 16 px in a picture of 960 by 720. There the other would reach the
/// rim or past it, where the click can as well be meant for what is beside the ball. Also
/// chosen, not measured.
const WITHIN: f64 = 0.75;

impl Object {
    /// What a click means. Only a clear answer may be followed without asking. To follow it
    /// or one that was chosen, give its centre and radius as the
    /// [`Target`](crate::follow::Target).
    pub fn guess(image: &Yuv, click: Point) -> Guess {
        match Self::outlined(image, click) {
            Guess::Clear(object)
                if object.centre.distance(click) > aim(image).min(WITHIN * object.radius) =>
            {
                Guess::Far(object)
            }
            guess => guess,
        }
    }

    /// Centre and size judged from the picture alone, however far off the middle the click
    /// is, so never [`Guess::Far`].
    pub fn outlined(image: &Yuv, click: Point) -> Guess {
        let rivals = View::new(image, click).rivals();
        match rivals[..] {
            [] => Guess::Nothing,
            [only] if only.doubts == [false; 3] => Guess::Clear(only.object),
            _ => Guess::Unclear(rivals.iter().map(|r| r.object).collect()),
        }
    }

    /// Centre and size chosen by the user.
    pub fn sized(image: &Yuv, centre: Point, radius: f64) -> Self {
        let radius = radius.clamp(MIN_RADIUS, MAX_RADIUS);
        Self {
            centre,
            radius,
            plane: clearest_plane(image, centre, &Shape::Disc(radius)),
        }
    }

    /// The same, followed by what makes the block stand out rather than the circle around it.
    pub fn cut_to(self, image: &Yuv, block: &Block) -> Self {
        let plane = clearest_plane(image, self.centre + block.middle, &Shape::Block(*block));
        Self { plane, ..self }
    }
}

/// The plane in which something about `middle` stands out from what is around it.
fn clearest_plane(image: &Yuv, middle: Point, shape: &Shape) -> usize {
    let region = Region {
        centre: middle,
        half: shape.reach(AROUND) + 8.0,
    };
    let of = |plane| {
        (
            plane,
            contrast(&Crop::cut(image, plane, region), middle, shape),
        )
    };
    stands_out(&[0, 1, 2].map(of), |s| *s).0
}

/// Something with an outline that holds the click.
#[derive(Clone, Copy, Debug)]
struct Rival {
    object: Object,
    /// Strength of its edge, made comparable across planes.
    clarity: f64,
    /// Value along the inside of it, on the same scale.
    inside: f64,
    /// Share of the way round that its edge can be seen.
    whole: f64,
    /// For each plane, whether the place clicked does not look like the rest of it there.
    doubts: [bool; 3],
}

/// How far a click may be off, in pixels.
fn aim(image: &Yuv) -> f64 {
    AIM * (image.width as f64).hypot(image.height as f64)
}

/// What is around a click, in each plane, also with the noise averaged out.
struct View {
    click: Point,
    aim: f64,
    biggest: f64,
    crops: [Crop; 3],
    calm: [Crop; 3],
}

impl View {
    fn new(image: &Yuv, click: Point) -> Self {
        let biggest = (image.width.min(image.height) as f64 / 3.0).clamp(MIN_RADIUS, MAX_RADIUS);
        let aim = aim(image);
        let region = Region {
            centre: click,
            half: 2.2 * biggest + aim + 8.0,
        };
        let crops = [0, 1, 2].map(|plane| Crop::cut(image, plane, region));
        Self {
            click,
            aim,
            biggest,
            calm: crops.each_ref().map(Crop::halved),
            crops,
        }
    }

    /// All that could have been meant, clearest first. Nothing if no outline holds the click.
    fn rivals(&self) -> Vec<Rival> {
        let mut all = rivals(self.outlines());
        if let Some(clearest) = all.first().map(|r| r.clarity) {
            for one in self.beside(clearest / CLEARLY) {
                let known =
                    |r: &Rival| same(&r.object, &one.object) || holds(&r.object, &one.object);
                if all.len() < CHOICES && !all.iter().any(known) {
                    all.push(one);
                }
            }
        }
        all.sort_by(|a, b| b.clarity.total_cmp(&a.clarity));
        all
    }

    /// Every closed outline that holds the click, clearest first. What is in front of one
    /// may be seen in another plane only, so all of them have a say in whether it looks
    /// alike.
    fn outlines(&self) -> Vec<Rival> {
        let mut has_specks = false;
        let mut found = Vec::new();
        for (plane, crop) in self.crops.iter().enumerate() {
            let (specks, whole): (Vec<_>, Vec<_>) =
                closed(crop, Clicked::On(self.click), self.biggest, FAINT)
                    .into_iter()
                    .partition(|o| o.radius < MEASURED);
            has_specks |= !specks.is_empty();
            found.extend(whole.iter().map(|o| Rival {
                doubts: self.doubts(o, plane),
                ..Rival::new(o, plane)
            }));
        }
        if has_specks {
            found.iter_mut().for_each(|one| one.doubts = [true; 3]);
        }
        found.sort_by(|a, b| b.clarity.total_cmp(&a.clarity));
        found
    }

    fn doubts(&self, found: &Outline, plane: usize) -> [bool; 3] {
        let mut doubts = self
            .calm
            .each_ref()
            .map(|c| found.has_in_front(c, self.click));
        doubts[plane] |= !found.is_like(&self.crops[plane], self.click);
        doubts
    }

    /// Outlines at least this clear that the click has just missed, clearest first. A click
    /// in a ball's shadow can be meant for the ball.
    fn beside(&self, least: f64) -> Vec<Rival> {
        let click = Clicked::Beside(self.click, self.aim, WITHIN);
        let mut found = Vec::new();
        for (plane, crop) in self.crops.iter().enumerate() {
            let faint = FAINT.max(least * margin(plane));
            let near = closed(crop, click, self.biggest, faint);
            let measured = near.iter().filter(|o| o.radius >= MEASURED);
            found.extend(measured.map(|o| Rival::new(o, plane)));
        }
        found.sort_by(|a, b| b.clarity.total_cmp(&a.clarity));
        found
    }
}

/// How much more a plane must stand out than brightness.
fn margin(plane: usize) -> f64 {
    if plane == 0 { 1.0 } else { COLOUR_MARGIN }
}

impl Rival {
    fn new(found: &Outline, plane: usize) -> Self {
        Self {
            object: Object {
                centre: found.centre,
                radius: found.radius,
                plane,
            },
            clarity: found.edge / margin(plane),
            inside: found.inside / margin(plane),
            whole: found.whole,
            doubts: [false; 3],
        }
    }
}

/// The clearest outline and those that could as well be what was clicked. However
/// faint, a thing in front of another or behind it could be what was meant.
fn rivals(found: Vec<Rival>) -> Vec<Rival> {
    let mut kept: Vec<Rival> = Vec::new();
    for one in found {
        let competes = kept
            .first()
            .is_none_or(|best| CLEARLY * one.clarity >= best.clarity || !shares_edge(&one, best));
        match kept.iter().position(|k| same(&k.object, &one.object)) {
            Some(k) => merge(&mut kept[k], one),
            None if competes && kept.len() < CHOICES => kept.push(one),
            _ => {}
        }
    }
    kept
}

/// Take in another outline of the same thing. What was seen in another plane stays in
/// doubt. In its own plane the truer outline decides, as one that sits badly never looks
/// alike.
fn merge(kept: &mut Rival, one: Rival) {
    let plane = one.object.plane;
    let is_truer = is_truer(&one, kept);
    if plane == kept.object.plane && !is_truer {
        return;
    }
    let mut doubts = [0, 1, 2].map(|c| kept.doubts[c] || one.doubts[c]);
    if is_truer {
        doubts[plane] = one.doubts[plane];
        // Lines and shapes behind can stretch it on one side.
        *kept = Rival {
            clarity: kept.clarity,
            ..one
        };
    }
    kept.doubts = doubts;
}

/// Whether the smaller of two only touches the outline of the larger from within, and
/// looks the same inside. Then it is no thing of its own, but owes its edge to the
/// larger.
fn shares_edge(a: &Rival, b: &Rival) -> bool {
    let (small, big) = if a.object.radius < b.object.radius {
        (a, b)
    } else {
        (b, a)
    };
    let Object { centre, radius, .. } = big.object;
    let beyond = small.object.radius + small.object.centre.distance(centre) - radius;
    let touches = beyond > -0.05 * radius && beyond < 0.4 * small.object.radius;
    let alike = (small.inside - big.inside).abs() < 0.5 * small.clarity;
    touches && alike && small.object.plane == big.object.plane
}

/// Whether it lies on an edge in clearly more directions than another outline of the
/// same thing does.
fn is_truer(one: &Rival, other: &Rival) -> bool {
    one.object.plane == other.object.plane && one.whole > other.whole + 0.1
}

/// Whether the smaller is all inside, as a highlight or a marking on a ball is.
fn holds(big: &Object, small: &Object) -> bool {
    big.centre.distance(small.centre) + small.radius <= big.radius
}

/// Whether both are the same thing.
fn same(a: &Object, b: &Object) -> bool {
    let (small, big) = (a.radius.min(b.radius), a.radius.max(b.radius));
    big < 1.3 * small && a.centre.distance(b.centre) < 0.3 * big
}

/// The brightness plane, unless a colour plane is much clearer.
fn stands_out<T: Copy>(planes: &[(usize, T)], strength: impl Fn(&T) -> f64) -> (usize, T) {
    let colour = if strength(&planes[1].1) > strength(&planes[2].1) {
        planes[1]
    } else {
        planes[2]
    };
    if strength(&colour.1) > COLOUR_MARGIN * strength(&planes[0].1) {
        colour
    } else {
        planes[0]
    }
}

/// How far around something counts as beside it, in narrow radii.
const AROUND: f64 = 1.5;

/// How much something differs from the mean of what is around it. A pattern on it counts. Where
/// what is around varies as much, as at the edge of a table, it counts for less.
fn contrast(crop: &Crop, middle: Point, shape: &Shape) -> f64 {
    let as_it_is = Pose::at(middle);
    let values = |from: f64, to: f64| -> Vec<f64> {
        let places = (0..crop.height).flat_map(|j| (0..crop.width).map(move |i| (i, j)));
        places
            .filter(|&(i, j)| {
                let share = shape.share(crop.centre_of(i, j) - middle, as_it_is);
                (from..to).contains(&share)
            })
            .map(|(i, j)| f64::from(crop.data[j * crop.width + i]))
            .collect()
    };
    let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len().max(1) as f64;
    let (inside, around) = (values(f64::NEG_INFINITY, 0.9), values(1.1, AROUND));
    if around.is_empty() {
        return 0.0;
    }
    let level = mean(&around);
    let [object, scenery] = [inside, around].map(|values| {
        mean(
            &values
                .iter()
                .map(|v| (v - level).powi(2))
                .collect::<Vec<_>>(),
        )
    });
    object / (object + scenery).sqrt().max(1e-9)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synth::{Pose, Scene};

    const USUAL_RADIUS: f64 = 15.0;

    /// The one a user would most likely choose. Of those about as clear as the clearest, a
    /// marking takes up a good part of the object it is on, while a board is many times larger
    /// than the ball before it. With nothing there, the click and a usual size.
    fn under(image: &Yuv, click: Point) -> Object {
        const ABOUT: f64 = 1.4;
        const MANY: f64 = 4.0;
        let rivals = View::new(image, click).rivals();
        let clearest = rivals.first().map_or(0.0, |r| r.clarity);
        let mut objects: Vec<Object> = rivals
            .iter()
            .filter(|r| ABOUT * r.clarity >= clearest)
            .map(|r| r.object)
            .collect();
        objects.sort_by(|a, b| a.radius.total_cmp(&b.radius));
        let largest = objects
            .iter()
            .rfind(|o| o.radius <= MANY * objects[0].radius);
        largest
            .copied()
            .unwrap_or_else(|| Object::sized(image, click, USUAL_RADIUS))
    }

    /// A long block is as bright as the wall, and the circle also holds a dark strip.
    #[test]
    fn a_block_is_followed_by_what_makes_it_stand_out_and_not_the_circle() {
        let (width, height) = (200, 200);
        let value = |plane: usize, x: usize, y: usize| match plane {
            0 if (118..130).contains(&y) => 30,
            0 => 150,
            _ if (60..140).contains(&x) && (90..110).contains(&y) => 160,
            _ => 128,
        };
        let mut data = Vec::new();
        for (plane, step) in [(0, 1), (1, 2), (2, 2)] {
            for y in (0..height).step_by(step) {
                data.extend((0..width).step_by(step).map(|x| value(plane, x, y)));
            }
        }
        let image = Yuv::new(width, height, data).unwrap();
        let object = Object::sized(&image, Point::new(100.0, 100.0), 38.0);
        let block = Block {
            middle: Point::default(),
            half: Point::new(40.0, 10.0),
            angle: 0.0,
        };
        assert_eq!(object.plane, 0);
        assert_ne!(object.cut_to(&image, &block).plane, 0);
    }

    fn check(scene: &Scene, centre: Point, click: Point, plane: usize) {
        let image = scene.render(Pose { centre, angle: 0.9 }, 3);
        let found = under(&image, click);
        assert!(
            found.centre.distance(centre) < 0.12 * scene.radius,
            "{found:?}"
        );
        assert!(
            (found.radius / scene.radius - 1.0).abs() < 0.12,
            "{found:?}"
        );
        assert_eq!(found.plane, plane);
    }

    #[test]
    fn a_careless_click_finds_the_whole_ball() {
        let centre = Point::new(300.3, 200.8);
        for radius in [8.0, 14.0, 30.0, 70.0] {
            let scene = Scene {
                radius,
                noise: 5.0,
                ..Scene::default()
            };
            // On the middle, on the marking, and near the rim.
            for away in [
                Point::new(0.0, 0.0),
                Point::new(0.28, 0.35),
                Point::new(-0.5, 0.5),
            ] {
                check(&scene, centre, centre + away * radius, 0);
            }
        }
    }

    #[test]
    fn a_ball_that_differs_only_in_colour_is_found() {
        let scene = Scene {
            ball: [90.0, 90.0, 200.0],
            marking: [90.0, 90.0, 200.0],
            texture: 3.0,
            noise: 3.0,
            ..Scene::default()
        };
        check(
            &scene,
            Point::new(200.0, 150.0),
            Point::new(203.0, 146.0),
            2,
        );
    }

    #[test]
    fn with_nothing_there_the_click_is_kept() {
        let scene = Scene {
            noise: 3.0,
            ..Scene::default()
        };
        let pose = Pose {
            centre: Point::new(500.0, 400.0),
            angle: 0.0,
        };
        let click = Point::new(120.5, 88.0);
        let found = under(&scene.render(pose, 1), click);
        assert_eq!((found.centre, found.radius), (click, USUAL_RADIUS));
    }
}
