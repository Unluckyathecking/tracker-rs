//! From pixels to lengths: lens, then plane, then axes.

use crate::geom::{Cov2, Point};
use nalgebra::{Matrix3, SMatrix, SVector, SymmetricEigen, Vector3};
use serde::{Deserialize, Serialize};
use thiserror::Error;

mod camera;
mod marks;

pub(crate) use camera::MOST as MOST_ON_EDGE;
pub(crate) use camera::OFF_HORIZON;
pub use camera::{FEWEST_ON_EDGE, go_round, in_order, is_in_view};
pub(crate) use marks::{Correction, MOST as MOST_MARKS};
pub use marks::{MARKS_ADVICE, Replaced};

/// Pixels between the ends of a line below which it has no length.
const NO_LENGTH: f64 = 1e-6;

/// The best that a person can place a point by hand, in pixels. In most videos it is worse:
/// ask [`Calibration::click_error`].
pub const CLICK_SIGMA: f64 = 0.5;

/// A click is out by about one point of the screen, and this many of them show the longer
/// side of the picture. Nobody has measured either. To do so, let several students click the
/// same sharp corners again and again, on the screens they use, and take the scatter.
const POINTS_ACROSS: f64 = 800.0;

/// Said instead of doubting it.
const AS_FAR: &str =
    "The uncertainty takes the scale to be as far from the camera as the object, as you said";

/// What fixes the size of things.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Scale {
    /// A line of known length, for a camera facing the motion squarely.
    Line { a: Point, b: Point, length: f64 },
    /// A rectangle of known size lying in the plane of motion, for a tilted
    /// camera. Corners run bottom left, bottom right, top right, top left.
    Rectangle {
        corners: [Point; 4],
        width: f64,
        height: f64,
    },
}

/// One-parameter radial distortion about the picture centre (Fitzgibbon 2001).
/// `bulge` is relative to half the picture diagonal; zero is a perfect lens.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lens {
    pub centre: Point,
    pub half_diagonal: f64,
    pub bulge: f64,
}

/// Everything needed to turn a pixel into a world position.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Calibration {
    pub lens: Lens,
    /// Places along an edge that is really straight, if the bulge of the lens comes from
    /// one. Set them with [`Calibration::with_straight_edge`]. A bulge without them is
    /// taken as exact.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edge: Vec<Point>,
    /// Without a scale, lengths are in pixels.
    pub scale: Option<Scale>,
    /// Marks between the two ends of a scale line along a ruler, in order. With its
    /// ends, all are the same real distance apart. Set them with
    /// [`Calibration::with_marks`]. For any other scale this must be empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks_between: Vec<Point>,
    /// Where the axes cross, in pixels, if the user has placed them. Otherwise
    /// [`Project::zero`](crate::project::Project::zero) says.
    pub origin: Option<Point>,
    /// Anticlockwise tilt of the x axis, in radians.
    pub angle: f64,
    pub unit: String,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum CalibrationError {
    #[error("The scale line has no length. Drag between two separate points.")]
    NoLine,
    #[error("The real length must be a positive number.")]
    BadLength,
    #[error(
        "Those four corners do not make a rectangle seen at an angle. Place them in order around it."
    )]
    BadRectangle,
    #[error(
        "The zero point of the axes is not on the flat surface that the rectangle shows, so \
         nothing can be measured from it. Move the zero point, or check the corners."
    )]
    ZeroUnseen,
    #[error(
        "The gaps between the marks on the ruler differ too much. One may be missing, or out of \
         order. Place a mark at every step from one end to the other."
    )]
    UnevenMarks,
    #[error("The marks do not fit a straight ruler. At least one is out of place. Check each one.")]
    StrayMark,
    #[error("There are too many marks on the ruler. Place no more than {MOST_MARKS}.")]
    TooManyMarks,
    #[error("The marks along the ruler do not go with the scale that is set. Set the scale again.")]
    LooseMarks,
    #[error(
        "The camera moved in this clip, and this cannot take that into account yet. The graph and \
         the table do."
    )]
    CameraMoves,
    #[error(
        "The camera moved in this clip. Mark at least two things in the background that stand \
         still, so that its motion can be taken out."
    )]
    FewFixedPoints,
    #[error(
        "Every place is taken back to frame {0}, where the length was drawn, so two fixed points \
         well apart are needed in it. Mark them there, or draw the length again in a frame that \
         shows two."
    )]
    FixedPointsUnseen(usize),
    #[error(
        "The axes were set in frame {0}, so two fixed points are needed in it. Mark them there, or \
         set the axes again in a frame that shows two."
    )]
    AxesUnseen(usize),
    #[error(
        "No motion of a camera fits the fixed points. Check that each one stays on the same thing \
         in every frame."
    )]
    NoCameraMotion,
    #[error("The fixed points were clicked again too often. Remove one, and follow it afresh.")]
    ManyFixedClicks,
    #[error(
        "A moving camera does not go together with a straight edge or with marks along the ruler \
         yet. Set the length again without them."
    )]
    CameraAndLens,
    #[error(
        "Pictures do not say when they were taken. Type the time between them, or how many were \
         taken a second."
    )]
    NoTimes,
    #[error(
        "One picture alone shows no motion, so there is no time, speed or graph. Lengths and \
         angles can be measured in it."
    )]
    OnePicture,
}

impl Lens {
    pub fn perfect(width: usize, height: usize) -> Self {
        let (w, h) = (width as f64, height as f64);
        Self {
            centre: Point::new(w / 2.0, h / 2.0),
            half_diagonal: w.hypot(h) / 2.0,
            bulge: 0.0,
        }
    }

    /// See [`Calibration::click_error`]. It takes the longer side because that is the safe
    /// one: an upright picture is often shown smaller, to fit its height.
    fn click_error(&self) -> f64 {
        let longer = 2.0 * self.centre.x.max(self.centre.y);
        CLICK_SIGMA.max(longer / POINTS_ACROSS)
    }

    fn straighten(&self, p: Point) -> Point {
        let d = p - self.centre;
        let r2 = (d.length() / self.half_diagonal).powi(2);
        self.centre + d * (1.0 / (1.0 + self.bulge * r2))
    }

    fn bend(&self, p: Point) -> Point {
        let d = p - self.centre;
        let r = d.length() / self.half_diagonal;
        let q = 4.0 * self.bulge * r * r;
        // Root of k r_u r_d^2 - r_d + r_u = 0 that tends to r_u as k tends to 0.
        let grow = 2.0 / (1.0 + (1.0 - q).max(0.0).sqrt());
        self.centre + d * grow
    }

    /// How far from straight an edge through these points comes out: the sum of squares off
    /// the best line, in units of the error of placing a point.
    fn bent(&self, points: &[Point]) -> f64 {
        let points: Vec<Point> = points.iter().map(|p| self.straighten(*p)).collect();
        crookedness(&points) / self.click_error().powi(2)
    }

    /// The bulge that makes points along a straight edge line up again.
    ///
    /// `None` when the edge says too little: fewer than three points, or an edge
    /// through the middle of the picture, which a bulging lens leaves straight.
    pub fn from_straight_edge(self, points: &[Point]) -> Option<Self> {
        if points.len() < 3 {
            return None;
        }
        let bent = |bulge: f64| Self { bulge, ..self }.bent(points);
        const LIMIT: f64 = 0.5;
        const STEPS: i32 = 100;
        let at = |i: i32| LIMIT * f64::from(i) / f64::from(STEPS);
        let best = (-STEPS..=STEPS).min_by(|a, b| bent(at(*a)).total_cmp(&bent(at(*b))))?;
        if best.abs() == STEPS {
            return None;
        }
        let (mut lo, mut hi) = (at(best - 1), at(best + 1));
        while hi - lo > 1e-7 {
            let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if bent(a) < bent(b) { hi = b } else { lo = a }
        }
        let bulge = (lo + hi) / 2.0;
        // Ask that a change of 0.1 stand out at four standard deviations.
        let nearby = bent(bulge - 0.1).min(bent(bulge + 0.1));
        (nearby - bent(bulge) > 16.0).then_some(Self { bulge, ..self })
    }
}

/// Sum of squared distances from the best line.
fn crookedness(points: &[Point]) -> f64 {
    let n = points.len() as f64;
    let mean = points.iter().fold(Point::default(), |a, p| a + *p) * (1.0 / n);
    let mut m = nalgebra::Matrix2::zeros();
    for p in points {
        let d = nalgebra::Vector2::new(p.x - mean.x, p.y - mean.y);
        m += d * d.transpose();
    }
    SymmetricEigen::new(m).eigenvalues.min().max(0.0)
}

impl Calibration {
    /// Pixels, y up.
    pub fn pixels(width: usize, height: usize) -> Self {
        Self {
            lens: Lens::perfect(width, height),
            edge: Vec::new(),
            scale: None,
            marks_between: Vec::new(),
            origin: None,
            angle: 0.0,
            unit: "m".into(),
        }
    }

    /// The standard error of a place put by hand, in pixels of the video. Whatever needs it
    /// takes it from here, so that no two parts of the program disagree.
    ///
    /// The screen shows a large picture smaller than it is, so there a click covers several
    /// pixels.
    pub fn click_error(&self) -> f64 {
        self.lens.click_error()
    }

    pub fn unit(&self) -> &str {
        if self.scale.is_some() {
            &self.unit
        } else {
            "px"
        }
    }

    /// `origin` is where the axes cross, which can depend on more than what is here.
    /// So ask [`Project::mapping`](crate::project::Project::mapping).
    pub(crate) fn mapping(&self, origin: Point) -> Result<Mapping, CalibrationError> {
        if let Some(correction) = self.correction()? {
            return self.corrected(&correction, &Correction::SURE, origin);
        }
        let plane = match self.scale {
            None => scaling(1.0),
            Some(Scale::Line { a, b, length }) => {
                let pixels = self.lens.straighten(a).distance(self.lens.straighten(b));
                if !(length.is_finite() && length > 0.0) {
                    return Err(CalibrationError::BadLength);
                }
                if !pixels.is_finite() || pixels < NO_LENGTH {
                    return Err(CalibrationError::NoLine);
                }
                scaling(length / pixels)
            }
            Some(Scale::Rectangle {
                corners,
                width,
                height,
            }) => {
                if !(width.is_finite() && width > 0.0 && height.is_finite() && height > 0.0) {
                    return Err(CalibrationError::BadLength);
                }
                homography(corners.map(|c| self.lens.straighten(c)), width, height)?
            }
        };
        self.on_plane(plane, origin)
    }

    fn on_plane(&self, plane: Matrix3<f64>, origin: Point) -> Result<Mapping, CalibrationError> {
        let back = plane.try_inverse().ok_or(CalibrationError::BadRectangle)?;
        let origin = apply(&plane, self.lens.straighten(origin));
        Ok(Mapping {
            lens: self.lens,
            plane,
            back,
            origin,
            angle: self.angle,
        })
    }

    /// Fractional uncertainty of every length, from placing the scale by hand.
    /// It is shared by all points, so it is not part of any one error bar. `None` if
    /// marks along a ruler, a rectangle or a straight edge correct the picture: then it
    /// differs over the picture, and no one number would do. See
    /// [`Ruler::scale_error_at`](crate::measure::Ruler::scale_error_at).
    pub fn scale_uncertainty(&self) -> Option<f64> {
        if self.along_marks_uncertainty().is_some() || !self.edge.is_empty() {
            return None;
        }
        let ends = self.click_error() * std::f64::consts::SQRT_2;
        match self.scale {
            None => Some(0.0),
            Some(Scale::Line { a, b, .. }) => Some(ends / a.distance(b).max(1.0)),
            Some(Scale::Rectangle { .. }) => None,
        }
    }

    /// What [`Calibration::scale_uncertainty`] cannot tell, as a sentence for the user. A
    /// kind of scale that settles one of these has only to leave it out here. `is_as_far` if
    /// the user said that the scale was as far from the camera as the object.
    pub(crate) fn not_covered(&self, is_as_far: bool) -> String {
        const DISTANCE: &str = "a scale nearer to the camera or further away than the object";
        const PLANE: &str = "motion nearer to the camera or further away than the flat surface \
                             of the rectangle";
        const LENS: &str = "a lens that bends the picture";
        const EDGE: &str = "a lens that one straight edge cannot correct";
        // Marks along a ruler tell about the lens, and the uncertainty covers the rest.
        let lens = match self.along_marks_uncertainty() {
            Some(_) => None,
            None if self.lens.bulge != 0.0 => Some(EDGE),
            None => Some(LENS),
        };
        let distance = match self.scale {
            None => return String::new(),
            Some(Scale::Line { .. }) => DISTANCE,
            Some(Scale::Rectangle { .. }) => PLANE,
        };
        match (is_as_far, lens) {
            (false, Some(lens)) => format!("The uncertainty does not cover {distance}, or {lens}."),
            (false, None) => format!("The uncertainty does not cover {distance}."),
            (true, Some(lens)) => format!("{AS_FAR}, and does not cover {lens}."),
            (true, None) => format!("{AS_FAR}."),
        }
    }
}

fn scaling(k: f64) -> Matrix3<f64> {
    Matrix3::from_diagonal(&Vector3::new(k, -k, 1.0))
}

fn apply(h: &Matrix3<f64>, p: Point) -> Point {
    let v = h * Vector3::new(p.x, p.y, 1.0);
    Point::new(v.x / v.z, v.y / v.z)
}

/// The projective map taking four picture corners to a real rectangle.
fn homography(c: [Point; 4], width: f64, height: f64) -> Result<Matrix3<f64>, CalibrationError> {
    let turn = |i: usize| {
        let (a, b, d) = (c[i], c[(i + 1) % 4], c[(i + 2) % 4]);
        let (u, v) = (b - a, d - b);
        (u.x * v.y - u.y * v.x) / (u.length() * v.length())
    };
    // Going round anticlockwise as seen, every corner turns the same way.
    if (0..4).any(|i| turn(i).is_nan() || turn(i) > -0.02) {
        return Err(CalibrationError::BadRectangle);
    }
    let real = [
        Point::new(0.0, 0.0),
        Point::new(width, 0.0),
        Point::new(width, height),
        Point::new(0.0, height),
    ];
    let mut a = SMatrix::<f64, 8, 8>::zeros();
    let mut b = SVector::<f64, 8>::zeros();
    for (i, (p, q)) in c.iter().zip(real).enumerate() {
        let (r, s) = (2 * i, 2 * i + 1);
        for (row, value, offset) in [(r, q.x, 0), (s, q.y, 3)] {
            a[(row, offset)] = p.x;
            a[(row, offset + 1)] = p.y;
            a[(row, offset + 2)] = 1.0;
            a[(row, 6)] = -p.x * value;
            a[(row, 7)] = -p.y * value;
            b[row] = value;
        }
    }
    let h = a.lu().solve(&b).ok_or(CalibrationError::BadRectangle)?;
    Ok(Matrix3::new(
        h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], 1.0,
    ))
}

/// A checked calibration, ready to use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mapping {
    lens: Lens,
    plane: Matrix3<f64>,
    back: Matrix3<f64>,
    origin: Point,
    angle: f64,
}

impl Mapping {
    pub fn to_world(&self, pixel: Point) -> Point {
        (apply(&self.plane, self.lens.straighten(pixel)) - self.origin).rotated(-self.angle)
    }

    /// As [`Calibration::click_error`].
    pub(crate) fn click_error(&self) -> f64 {
        self.lens.click_error()
    }

    pub fn to_pixel(&self, world: Point) -> Point {
        let plane = world.rotated(self.angle) + self.origin;
        self.lens.bend(apply(&self.back, plane))
    }

    /// Carry a pixel covariance into world units.
    pub fn covariance(&self, pixel: Point, cov: Cov2) -> Cov2 {
        const H: f64 = 0.01;
        let slope =
            |step: Point| (self.to_world(pixel + step) - self.to_world(pixel - step)) * (0.5 / H);
        let (dx, dy) = (slope(Point::new(H, 0.0)), slope(Point::new(0.0, H)));
        cov.through([[dx.x, dy.x], [dx.y, dy.y]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Point, b: Point, tol: f64) {
        assert!(a.distance(b) < tol, "{a:?} is not {b:?}");
    }

    #[test]
    fn a_line_sets_the_scale_and_y_points_up() {
        let cal = Calibration {
            scale: Some(Scale::Line {
                a: Point::new(100.0, 100.0),
                b: Point::new(100.0, 300.0),
                length: 2.0,
            }),
            ..Calibration::pixels(640, 480)
        };
        let m = cal.mapping(Point::new(100.0, 300.0)).unwrap();
        close(
            m.to_world(Point::new(200.0, 100.0)),
            Point::new(1.0, 2.0),
            1e-12,
        );
        let cov = m.covariance(Point::new(200.0, 100.0), Cov2::round(1.0));
        assert!((cov.sigma_x() - 0.01).abs() < 1e-9);
        assert!((cal.scale_uncertainty().unwrap() - 0.8 * 2f64.sqrt() / 200.0).abs() < 1e-12);
    }

    #[test]
    fn a_click_is_out_by_a_point_of_the_screen_and_never_under_half_a_pixel() {
        for ((width, height), error) in [
            ((320, 240), 0.5),
            ((640, 480), 0.8),
            ((1920, 1080), 2.4),
            ((1080, 1920), 2.4),
            ((3840, 2160), 4.8),
        ] {
            let found = Calibration::pixels(width, height).click_error();
            assert!((found - error).abs() < 1e-12, "{width} x {height}: {found}");
        }
    }

    #[test]
    fn tilted_axes_follow_a_slope() {
        let cal = Calibration {
            angle: 30f64.to_radians(),
            ..Calibration::pixels(640, 480)
        };
        // 100 px along a line rising at 30 degrees lies on the x axis.
        let up_slope = Point::new(100.0 * 30f64.to_radians().cos(), -50.0);
        close(
            cal.mapping(Point::default()).unwrap().to_world(up_slope),
            Point::new(100.0, 0.0),
            1e-9,
        );
    }

    #[test]
    fn a_rectangle_undoes_a_tilted_camera() {
        // A made-up pinhole view of the plane, independent of the solver.
        let see = |x: f64, y: f64| {
            let depth = 4.0 + 0.5 * x - 0.3 * y;
            Point::new(320.0 + 600.0 * x / depth, 240.0 - 600.0 * y / depth)
        };
        let cal = Calibration {
            scale: Some(Scale::Rectangle {
                corners: [see(0.0, 0.0), see(1.0, 0.0), see(1.0, 0.8), see(0.0, 0.8)],
                width: 1.0,
                height: 0.8,
            }),
            ..Calibration::pixels(640, 480)
        };
        let m = cal.mapping(see(0.0, 0.0)).unwrap();
        for (x, y) in [(0.3, 0.5), (-0.4, 1.1), (1.2, -0.2)] {
            close(m.to_world(see(x, y)), Point::new(x, y), 1e-9);
            close(m.to_pixel(Point::new(x, y)), see(x, y), 1e-6);
        }
    }

    #[test]
    fn a_straight_edge_finds_the_lens_bulge() {
        let ideal = Lens::perfect(1920, 1080);
        for bulge in [-0.15, 0.08] {
            let real = Lens { bulge, ..ideal };
            let edge: Vec<Point> = (0..7)
                .map(|i| {
                    real.bend(Point::new(
                        100.0 + 280.0 * f64::from(i),
                        120.0 + 5.0 * f64::from(i),
                    ))
                })
                .collect();
            let found = ideal.from_straight_edge(&edge).unwrap();
            assert!(
                (found.bulge - bulge).abs() < 1e-4,
                "{} for {bulge}",
                found.bulge
            );
            let p = Point::new(300.0, 900.0);
            close(real.straighten(real.bend(p)), p, 1e-9);
        }
        assert!(ideal.from_straight_edge(&[Point::default(); 2]).is_none());
        // Lines through the middle stay straight whatever the lens.
        let level: Vec<Point> = (0..7)
            .map(|i| Point::new(100.0 + 280.0 * f64::from(i), 540.0))
            .collect();
        assert!(ideal.from_straight_edge(&level).is_none());
    }

    #[test]
    fn bad_input_is_refused() {
        let with = |scale| Calibration {
            scale: Some(scale),
            ..Calibration::pixels(640, 480)
        };
        let p = Point::new(5.0, 5.0);
        let line = |b, length| with(Scale::Line { a: p, b, length }).mapping(p);
        assert_eq!(line(p, 1.0), Err(CalibrationError::NoLine));
        assert_eq!(
            line(Point::new(9.0, 5.0), 0.0),
            Err(CalibrationError::BadLength)
        );
        assert_eq!(
            line(Point::new(9.0, 5.0), f64::NAN),
            Err(CalibrationError::BadLength)
        );
        let square = |corners| {
            with(Scale::Rectangle {
                corners,
                width: 1.0,
                height: 1.0,
            })
            .mapping(p)
        };
        let at = |x, y| Point::new(x, y);
        // Crossed, collinear and clockwise corners.
        assert!(square([at(0.0, 9.0), at(9.0, 0.0), at(9.0, 9.0), at(0.0, 0.0)]).is_err());
        assert!(square([at(0.0, 0.0), at(1.0, 0.0), at(2.0, 0.0), at(3.0, 0.0)]).is_err());
        assert!(square([at(0.0, 0.0), at(9.0, 0.0), at(9.0, 9.0), at(0.0, 9.0)]).is_err());
    }
}
