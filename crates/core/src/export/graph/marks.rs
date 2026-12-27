//! The marks that stand for points. They differ in shape and not only in colour, so that
//! they can be told apart in black and white.

use std::fmt::Write;

// Dark points, a mid-tone line and pale crosses stay apart in black and white.
// The hues are told apart with every common kind of colour blindness (Okabe and
// Ito 2008), and the shapes differ as well.
const POINT: &str = "#00324d";
const BAR: &str = "#5b7a8c";
const LEFT_OUT: &str = "#8a8a8a";

/// Of further objects, as in the window.
const OTHERS: [&str; 5] = ["#7a2e67", "#1d2b12", "#4728a2", "#a0602f", "#6e6e6e"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    Circle,
    Square,
    Diamond,
    Up,
    Down,
    Cross,
    Plus,
    /// Hollow, so that nobody takes it for a point that was measured.
    Ring,
    /// Hollow too, and larger, as on the screen.
    ToCheck,
    LeftOut,
}

/// The colour of the points of an object.
pub(super) fn colour(look: usize) -> &'static str {
    match look {
        0 => POINT,
        n => OTHERS[(n - 1).min(OTHERS.len() - 1)],
    }
}

/// The colour of its error bars, which are paler.
pub(super) fn colour_of_bars(look: usize) -> &'static str {
    if look == 0 { BAR } else { colour(look) }
}

impl Shape {
    /// The shape that the window gives an object. Only circles have another one for points
    /// placed by hand.
    pub fn of(look: usize, by_hand: bool) -> Self {
        match look {
            0 if by_hand => Self::Square,
            0 => Self::Circle,
            1 => Self::Diamond,
            2 => Self::Up,
            3 => Self::Down,
            4 => Self::Cross,
            _ => Self::Plus,
        }
    }

    pub fn draw(self, body: &mut String, (x, y): (f64, f64), r: f64, colour: &str) {
        let mut polygon = |corners: &[(f64, f64)], paint: &str| {
            let _ = write!(body, "<path d=\"");
            for (k, (across, down)) in corners.iter().enumerate() {
                let to = if k == 0 { 'M' } else { 'L' };
                let _ = write!(body, "{to}{:.2} {:.2}", x + across * r, y + down * r);
            }
            let _ = writeln!(body, "Z\" {paint}/>");
        };
        let filled = format!("fill=\"{colour}\"");
        match self {
            Self::Circle => {
                let _ = writeln!(
                    body,
                    "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"{r:.2}\" fill=\"{colour}\"/>"
                );
            }
            Self::Ring => {
                let _ = writeln!(
                    body,
                    "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"{r:.2}\" fill=\"#ffffff\" \
                     stroke=\"{colour}\" stroke-width=\"1.5\"/>"
                );
            }
            Self::Square => {
                polygon(
                    &[(-0.9, -0.9), (0.9, -0.9), (0.9, 0.9), (-0.9, 0.9)],
                    &filled,
                );
            }
            Self::Diamond => {
                polygon(&[(0.0, -1.2), (1.2, 0.0), (0.0, 1.2), (-1.2, 0.0)], &filled);
            }
            Self::Up => polygon(&[(0.0, -1.2), (1.1, 0.9), (-1.1, 0.9)], &filled),
            Self::Down => polygon(&[(0.0, 1.2), (-1.1, -0.9), (1.1, -0.9)], &filled),
            Self::ToCheck => polygon(
                &[(0.0, -1.7), (1.5, 1.0), (-1.5, 1.0)],
                &format!("fill=\"#ffffff\" stroke=\"{colour}\" stroke-width=\"1.4\""),
            ),
            Self::LeftOut => {
                let d = 2.0 * r;
                let (l, t, b) = (x - r, y - r, y + r);
                let _ = writeln!(
                    body,
                    "<path d=\"M{l:.2} {t:.2}l{d:.2} {d:.2}M{l:.2} {b:.2}l{d:.2} -{d:.2}\" \
                     stroke=\"{LEFT_OUT}\" stroke-width=\"2\"/>"
                );
            }
            Self::Cross | Self::Plus => {
                let width = (0.7 * r).max(1.0);
                let (l, t, d) = match self {
                    Self::Cross => (0.9 * r, 0.9 * r, 1.8 * r),
                    _ => (1.2 * r, 0.0, 2.4 * r),
                };
                let (l, t) = (x - l, y - t);
                let path = match self {
                    Self::Cross => {
                        let b = t + d;
                        format!("M{l:.2} {t:.2}l{d:.2} {d:.2}M{l:.2} {b:.2}l{d:.2} -{d:.2}")
                    }
                    _ => {
                        let top = y - 0.5 * d;
                        format!("M{l:.2} {t:.2}h{d:.2}M{x:.2} {top:.2}v{d:.2}")
                    }
                };
                let _ = writeln!(
                    body,
                    "<path d=\"{path}\" stroke=\"{colour}\" stroke-width=\"{width:.2}\"/>"
                );
            }
        }
    }
}
