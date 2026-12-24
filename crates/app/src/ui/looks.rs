//! The colours and shapes that tell objects apart, on the video and on the graph.

use crate::model::LOOKS;
use eframe::egui::{Color32, Painter, Pos2, Shape, Stroke, Ui, vec2};
use egui_plot::MarkerShape;

/// What each is called. The first is the one that a single object has.
pub const NAMES: [&str; LOOKS] = [
    "Blue circle",
    "Pink diamond",
    "Green triangle",
    "Purple triangle pointing down",
    "Brown cross",
    "Grey plus sign",
];

/// Chosen by a search for colours that differ most for people with any of the common
/// kinds of colour blindness, from each other and from the fitted curve. The test below
/// holds them to it.
const LIGHT: [Color32; LOOKS] = [
    Color32::from_rgb(0x00, 0x72, 0xB2),
    Color32::from_rgb(0x7A, 0x2E, 0x67),
    Color32::from_rgb(0x1D, 0x2B, 0x12),
    Color32::from_rgb(0x47, 0x28, 0xA2),
    Color32::from_rgb(0xB2, 0x73, 0x4D),
    Color32::from_rgb(0x80, 0x80, 0x80),
];

const DARK: [Color32; LOOKS] = [
    Color32::from_rgb(0x56, 0xB4, 0xE9),
    Color32::from_rgb(0xEA, 0x2F, 0x9C),
    Color32::from_rgb(0xAD, 0xFF, 0x99),
    Color32::from_rgb(0x8C, 0x6B, 0xEF),
    Color32::from_rgb(0xA1, 0x7E, 0x62),
    Color32::from_rgb(0xD5, 0xD5, 0xD5),
];

pub fn colours(ui: &Ui) -> &'static [Color32; LOOKS] {
    if ui.visuals().dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

pub fn colour(ui: &Ui, look: usize) -> Color32 {
    colours(ui)[look]
}

/// The shape on the graph. Only circles have another one for points put by hand.
pub fn marker(look: usize, by_hand: bool) -> MarkerShape {
    match look {
        0 if by_hand => MarkerShape::Square,
        0 => MarkerShape::Circle,
        1 => MarkerShape::Diamond,
        2 => MarkerShape::Up,
        3 => MarkerShape::Down,
        4 => MarkerShape::Cross,
        _ => MarkerShape::Plus,
    }
}

/// The same shape anywhere else.
pub fn paint(painter: &Painter, look: usize, at: Pos2, radius: f32, colour: Color32) {
    let polygon = |corners: &[(f32, f32)]| {
        let corners = corners.iter().map(|&(x, y)| at + vec2(x, y) * radius);
        Shape::convex_polygon(corners.collect(), colour, Stroke::NONE)
    };
    let line = Stroke::new(0.8 * radius, colour);
    let across = |x: f32, y: f32| {
        let reach = vec2(x, y) * radius;
        Shape::line_segment([at - reach, at + reach], line)
    };
    match look {
        0 => {
            painter.circle_filled(at, radius, colour);
        }
        1 => {
            painter.add(polygon(&[(0.0, -1.2), (1.2, 0.0), (0.0, 1.2), (-1.2, 0.0)]));
        }
        2 => {
            painter.add(polygon(&[(0.0, -1.2), (1.1, 0.9), (-1.1, 0.9)]));
        }
        3 => {
            painter.add(polygon(&[(0.0, 1.2), (-1.1, -0.9), (1.1, -0.9)]));
        }
        4 => painter.extend([across(0.9, 0.9), across(0.9, -0.9)]),
        _ => painter.extend([across(1.2, 0.0), across(0.0, 1.2)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Rgb = [f64; 3];

    /// Seen in full, and without each of the three kinds of cone (Machado, Oliveira and
    /// Fernandes 2009, whole loss).
    const EYES: [[Rgb; 3]; 4] = [
        [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        [
            [0.152286, 1.052583, -0.204868],
            [0.114503, 0.786281, 0.099216],
            [-0.003882, -0.048116, 1.051998],
        ],
        [
            [0.367322, 0.860646, -0.227968],
            [0.280085, 0.672501, 0.047413],
            [-0.011820, 0.042940, 0.968881],
        ],
        [
            [1.255528, -0.076749, -0.178779],
            [-0.078411, 0.930809, 0.147602],
            [0.004733, 0.691367, 0.303900],
        ],
    ];

    /// From linear sRGB to CIE XYZ.
    const XYZ: [Rgb; 3] = [
        [0.4124, 0.3576, 0.1805],
        [0.2126, 0.7152, 0.0722],
        [0.0193, 0.1192, 0.9505],
    ];

    fn times(matrix: &[Rgb; 3], v: Rgb) -> Rgb {
        matrix.map(|row| row.iter().zip(v).map(|(a, b)| a * b).sum())
    }

    fn linear(colour: Color32) -> Rgb {
        [colour.r(), colour.g(), colour.b()].map(|part| {
            let part = f64::from(part) / 255.0;
            if part <= 0.04045 {
                part / 12.92
            } else {
                ((part + 0.055) / 1.055).powf(2.4)
            }
        })
    }

    /// CIE L*a*b*, in which a step of about 2 can just be seen.
    fn lab(colour: Rgb) -> Rgb {
        let [x, y, z] = times(&XYZ, colour.map(|part| part.clamp(0.0, 1.0)));
        let [x, y, z] = [x / 0.9505, y, z / 1.089].map(|t: f64| {
            if t > 0.008856 {
                t.cbrt()
            } else {
                7.787 * t + 16.0 / 116.0
            }
        });
        [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
    }

    fn difference(a: Color32, b: Color32) -> f64 {
        let seen = EYES.iter().map(|eye| {
            let [a, b] = [a, b].map(|colour| lab(times(eye, linear(colour))));
            let squares = a.iter().zip(b).map(|(a, b)| (a - b).powi(2));
            squares.sum::<f64>().sqrt()
        });
        seen.fold(f64::INFINITY, f64::min)
    }

    fn contrast(a: Color32, b: Color32) -> f64 {
        let [a, b] = [a, b].map(|colour| times(&XYZ, linear(colour))[1] + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn everyone_can_tell_the_objects_apart() {
        let rgb = Color32::from_rgb;
        // The panel, the tape and the fitted curve, in light and dark.
        let light = [rgb(0xEE, 0xF3, 0xF3), rgb(0xF3, 0xEB, 0xD8)];
        let dark = [rgb(0x12, 0x19, 0x1B), rgb(0x33, 0x35, 0x2F)];
        for (looks, behind, fit) in [
            (LIGHT, light, rgb(0xD5, 0x5E, 0x00)),
            (DARK, dark, rgb(0xE6, 0x9F, 0x00)),
        ] {
            for (k, look) in looks.into_iter().enumerate() {
                for behind in behind {
                    let contrast = contrast(look, behind);
                    assert!(contrast >= 3.0, "{} {contrast}", NAMES[k]);
                }
                for other in looks[..k].iter().chain([&fit]) {
                    let difference = difference(look, *other);
                    assert!(difference >= 20.0, "{} {other:?} {difference}", NAMES[k]);
                }
            }
        }
    }
}
