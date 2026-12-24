//! Finding the object under a click, or saying that it is unclear.

use super::crop::{Crop, Region};
use super::outline::{MEASURED, closed};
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
    /// picture cannot say which was meant, so ask. A single one does not look like the
    /// place clicked, so that could be something else in front of it.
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

/// The same as a share of the radius, for small things.
const WITHIN: f64 = 0.75;

impl Object {
    /// Lab only.
    pub fn why(image: &Yuv, click: Point) {
        let biggest = (image.width.min(image.height) as f64 / 3.0).clamp(MIN_RADIUS, MAX_RADIUS);
        let region = Region {
            centre: click,
            half: 2.2 * biggest + 8.0,
        };
        let crops = [0, 1, 2].map(|plane| Crop::cut(image, plane, region));
        let calm = crops.each_ref().map(Crop::halved);
        for (plane, crop) in crops.iter().enumerate() {
            let (x, y) = crop.inside(click);
            for o in closed(crop, click, biggest, FAINT) {
                println!(
                    "  FOUND plane {plane} centre {:.2} {:.2} radius {:.2} edge {:.1} whole {:.2} inside {:.1} clicked {:.1} like {} in front {:?}",
                    o.centre.x,
                    o.centre.y,
                    o.radius,
                    o.edge,
                    o.whole,
                    o.inside,
                    crop.linear(x, y),
                    o.is_like(crop, click),
                    calm.each_ref().map(|c| o.has_in_front(c, click))
                );
            }
        }
    }

    /// What a click means. Only a clear answer may be followed without asking. To follow it
    /// or one that was chosen, give its centre and radius as the
    /// [`Target`](crate::follow::Target).
    pub fn guess(image: &Yuv, click: Point) -> Guess {
        let diagonal = (image.width as f64).hypot(image.height as f64);
        match Self::outlined(image, click) {
            Guess::Clear(object)
                if object.centre.distance(click) > (AIM * diagonal).min(WITHIN * object.radius) =>
            {
                Guess::Far(object)
            }
            guess => guess,
        }
    }

    /// Centre and size judged from the picture alone, however far off the middle the click
    /// is, so never [`Guess::Far`].
    pub fn outlined(image: &Yuv, click: Point) -> Guess {
        let rivals = rivals(outlines(image, click));
        match rivals[..] {
            [] => Guess::Nothing,
            [only] if only.alike => Guess::Clear(only.object),
            _ => Guess::Unclear(rivals.iter().map(|r| r.object).collect()),
        }
    }

    /// Centre and size chosen by the user.
    pub fn sized(image: &Yuv, centre: Point, radius: f64) -> Self {
        let radius = radius.clamp(MIN_RADIUS, MAX_RADIUS);
        let region = Region {
            centre,
            half: 1.5 * radius + 8.0,
        };
        let spread = (0..3)
            .map(|plane| {
                (
                    plane,
                    spread(&Crop::cut(image, plane, region), centre, radius),
                )
            })
            .collect::<Vec<_>>();
        Self {
            centre,
            radius,
            plane: stands_out(&spread, |s| *s).0,
        }
    }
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
    /// Whether the place clicked looks like the rest of it.
    alike: bool,
}

/// Every closed outline that holds the click, clearest first. What is in front of one may
/// be seen in another plane only, so all of them have a say in whether it looks alike.
fn outlines(image: &Yuv, click: Point) -> Vec<Rival> {
    let biggest = (image.width.min(image.height) as f64 / 3.0).clamp(MIN_RADIUS, MAX_RADIUS);
    let region = Region {
        centre: click,
        half: 2.2 * biggest + 8.0,
    };
    let crops = [0, 1, 2].map(|plane| Crop::cut(image, plane, region));
    let calm = crops.each_ref().map(Crop::halved);
    let mut has_specks = false;
    let mut found = Vec::new();
    for (plane, crop) in crops.iter().enumerate() {
        let margin = if plane == 0 { 1.0 } else { COLOUR_MARGIN };
        let (specks, whole): (Vec<_>, Vec<_>) = closed(crop, click, biggest, FAINT)
            .into_iter()
            .partition(|o| o.radius < MEASURED);
        has_specks |= !specks.is_empty();
        found.extend(whole.iter().map(|o| Rival {
            object: Object {
                centre: o.centre,
                radius: o.radius,
                plane,
            },
            clarity: o.edge / margin,
            inside: o.inside / margin,
            whole: o.whole,
            alike: o.is_like(crop, click) && !calm.iter().any(|c| o.has_in_front(c, click)),
        }));
    }
    for one in &mut found {
        one.alike &= !has_specks;
    }
    found.sort_by(|a, b| b.clarity.total_cmp(&a.clarity));
    found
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
            // Lines and shapes behind can stretch it on one side.
            Some(k) => {
                let (clarity, alike) = (kept[k].clarity, kept[k].alike && one.alike);
                if is_truer(&one, &kept[k]) {
                    kept[k] = Rival { clarity, ..one };
                }
                kept[k].alike = alike;
            }
            None if competes && kept.len() < CHOICES => kept.push(one),
            _ => {}
        }
    }
    kept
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

/// Standard deviation of the values in and just around a disc.
fn spread(crop: &Crop, centre: Point, radius: f64) -> f64 {
    let reach = 1.2 * radius;
    let (mut n, mut sum, mut squares) = (0.0, 0.0, 0.0);
    for j in 0..crop.height {
        for i in 0..crop.width {
            if crop.centre_of(i, j).distance(centre) <= reach {
                let v = f64::from(crop.data[j * crop.width + i]);
                (n, sum, squares) = (n + 1.0, sum + v, squares + v * v);
            }
        }
    }
    if n == 0.0 {
        return 0.0;
    }
    (squares / n - (sum / n).powi(2)).max(0.0).sqrt()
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
        let rivals = rivals(outlines(image, click));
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
