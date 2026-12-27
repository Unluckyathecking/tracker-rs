//! Models to begin with, each with named numbers.

use super::{Law, Start};
use crate::geom::Point;

/// In metres a second squared.
const G: f64 = 9.81;

/// What a number stands for, which gives its unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Length,
    Speed,
    Acceleration,
    Mass,
    /// Of a spring.
    Stiffness,
    /// In degrees.
    Angle,
}

impl Sort {
    /// Written plainly, such as `m/s^2`.
    pub fn unit(self, length: &str) -> String {
        match self {
            Self::Length => length.into(),
            Self::Speed => format!("{length}/s"),
            Self::Acceleration => format!("{length}/s^2"),
            Self::Mass => "kg".into(),
            Self::Stiffness => format!("N/{length}"),
            Self::Angle => "°".into(),
        }
    }
}

/// One number of a model.
#[derive(Clone, Copy, Debug)]
pub struct About {
    /// As in the formulas.
    pub name: &'static str,
    pub words: &'static str,
    pub sort: Sort,
    /// What it begins with.
    first: fn(&Given) -> f64,
}

/// What the first numbers are worked out from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Given {
    /// In the unit of length.
    pub metres: f64,
    pub start: Start,
    /// The corners of the box round all points.
    pub low: Point,
    pub high: Point,
}

#[derive(Clone, Copy, Debug)]
pub struct Ready {
    pub name: &'static str,
    /// What it takes to be so, in one or two sentences.
    pub about: &'static str,
    pub law: Law,
    pub formulas: [&'static str; 2],
    /// In any order.
    pub numbers: &'static [About],
}

const GRAVITY: About = About {
    name: "g",
    words: "Free-fall acceleration",
    sort: Sort::Acceleration,
    first: |given| G / given.metres,
};

pub const READY: [Ready; 6] = [
    Ready {
        name: "Constant speed",
        about: "Nothing pushes or pulls it, or everything cancels out.",
        law: Law::Place,
        formulas: ["x0 + vx0*(t - t0)", "y0 + vy0*(t - t0)"],
        numbers: &[],
    },
    Ready {
        name: "Free fall",
        about: "It is let go from rest, and only its weight pulls on it.",
        law: Law::Place,
        formulas: ["x0", "y0 - 0.5*g*(t - t0)^2"],
        numbers: &[GRAVITY],
    },
    Ready {
        name: "Throw",
        about: "Only its weight pulls on it. There is no air.",
        law: Law::Place,
        formulas: ["x0 + vx0*(t - t0)", "y0 + vy0*(t - t0) - 0.5*g*(t - t0)^2"],
        numbers: &[GRAVITY],
    },
    Ready {
        name: "Fall with air resistance",
        about: "The air holds it back with the square of its speed. After a long fall it keeps \
                the speed vmax.",
        law: Law::Acceleration,
        formulas: ["-g*v*vx/vmax^2", "-g - g*v*vy/vmax^2"],
        numbers: &[
            GRAVITY,
            About {
                name: "vmax",
                words: "Speed after a long fall",
                sort: Sort::Speed,
                first: |given| 10.0 / given.metres,
            },
        ],
    },
    Ready {
        name: "Spring",
        about: "A spring pulls it back to where it would rest. For one that hangs, that place is \
                where its weight and the spring cancel out.",
        law: Law::Force,
        formulas: ["-k*(x - xr)", "-k*(y - yr)"],
        numbers: &[
            About {
                name: "m",
                words: "Mass",
                sort: Sort::Mass,
                first: |_| 1.0,
            },
            About {
                name: "k",
                words: "Stiffness of the spring",
                sort: Sort::Stiffness,
                first: |given| 10.0 * given.metres,
            },
            About {
                name: "xr",
                words: "Resting place across",
                sort: Sort::Length,
                first: |given| 0.5 * (given.low.x + given.high.x),
            },
            About {
                name: "yr",
                words: "Resting place up",
                sort: Sort::Length,
                first: |given| 0.5 * (given.low.y + given.high.y),
            },
        ],
    },
    Ready {
        name: "Pendulum",
        about: "It is let go from rest at the angle A. This is for small swings: at 20° a real \
                one takes 0.8 % longer for each swing, and at 40° 3 %.",
        law: Law::Place,
        formulas: [
            "xp + L*sin(A*pi/180*cos(sqrt(g/L)*(t - t0)))",
            "yp - L*cos(A*pi/180*cos(sqrt(g/L)*(t - t0)))",
        ],
        numbers: &[
            About {
                name: "L",
                words: "Length to the middle of the object",
                sort: Sort::Length,
                first: |given| 1.0 / given.metres,
            },
            About {
                name: "A",
                words: "Angle at the start",
                sort: Sort::Angle,
                first: |given| {
                    let across = given.start.place.x - 0.5 * (given.low.x + given.high.x);
                    let angle = (across * given.metres).clamp(-1.0, 1.0).asin().to_degrees();
                    if angle == 0.0 { 10.0 } else { angle }
                },
            },
            GRAVITY,
            About {
                name: "xp",
                words: "Where it hangs from, across",
                sort: Sort::Length,
                first: |given| 0.5 * (given.low.x + given.high.x),
            },
            About {
                name: "yp",
                words: "Where it hangs from, up",
                sort: Sort::Length,
                first: |given| given.low.y + 1.0 / given.metres,
            },
        ],
    },
];

impl Ready {
    /// The one with these formulas.
    pub fn with(law: Law, formulas: [&str; 2]) -> Option<&'static Self> {
        READY
            .iter()
            .find(|ready| ready.law == law && ready.formulas == formulas)
    }

    pub fn about(&self, number: &str) -> Option<&About> {
        self.numbers.iter().find(|about| about.name == number)
    }

    /// The value that a number begins with.
    pub fn first(&self, number: &str, given: &Given) -> Option<f64> {
        let about = self.about(number)?;
        // Nobody types more digits than these, and more would fill the boxes.
        Some(round((about.first)(given)))
    }
}

/// With four digits.
pub fn round(value: f64) -> f64 {
    format!("{value:.3e}").parse().unwrap_or(value)
}
