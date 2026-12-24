//! The arc between the arms, with an arrow for the way that the angle is counted.

use crate::tools::Canvas;
use eframe::egui::{Color32, Pos2, Shape, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// In points on the screen.
const RADIUS: f32 = 40.0;
const LEAST_RADIUS: f32 = 10.0;
const BARB: f32 = 8.0;

/// How far to turn from one arm to the other, anticlockwise. `is_positive` is what was
/// measured, as an arc of nearly half a turn could go either way round.
fn sweep(from: Vec2, to: Vec2, is_positive: bool) -> f32 {
    // The screen's y goes down.
    let turn = from.angle() - to.angle();
    let turn = PI - (PI - turn).rem_euclid(TAU);
    if turn.abs() > FRAC_PI_2 && (turn > 0.0) != is_positive {
        turn - TAU * turn.signum()
    } else {
        turn
    }
}

pub fn paint(canvas: &Canvas<'_>, corner: Pos2, from: Pos2, to: Pos2, is_positive: bool) {
    let (from, to) = (from - corner, to - corner);
    let radius = RADIUS.min(0.6 * from.length().min(to.length()));
    if radius < LEAST_RADIUS {
        return;
    }
    let sweep = sweep(from, to, is_positive);
    let pieces = (sweep.abs() / 0.1).ceil().max(1.0) as usize;
    let at = |part: f32| corner + radius * Vec2::angled(from.angle() - part * sweep);
    let arc: Vec<Pos2> = (0..=pieces).map(|k| at(k as f32 / pieces as f32)).collect();
    let (painter, colour) = (canvas.painter(), canvas.colour());
    if sweep.abs() < PI {
        let slice = [corner].into_iter().chain(arc.iter().copied()).collect();
        let fill = colour.gamma_multiply(0.25);
        painter.add(Shape::convex_polygon(slice, fill, Stroke::NONE));
    }
    let mut lines = vec![arc];
    // An arrow longer than its arc would point the wrong way.
    if radius * sweep.abs() > 2.0 * BARB {
        let tip = at(1.0);
        let back = (at(1.0 - BARB / (radius * sweep.abs())) - tip).angle();
        let barb = |side: f32| tip + BARB * Vec2::angled(back + side);
        lines.push(vec![barb(0.5), tip, barb(-0.5)]);
    }
    let dark = Stroke::new(4.0, Color32::from_black_alpha(170));
    for stroke in [dark, Stroke::new(2.0, colour)] {
        for line in &lines {
            painter.add(Shape::line(line.clone(), stroke));
        }
    }
}

/// The line that an angle is counted from where there is nothing to see.
pub fn dashed(canvas: &Canvas<'_>, from: Pos2, to: Pos2) {
    let painter = canvas.painter();
    let dark = Stroke::new(3.5, Color32::from_black_alpha(170));
    for stroke in [dark, Stroke::new(1.5, canvas.colour())] {
        painter.extend(Shape::dashed_line(&[from, to], stroke, 6.0, 5.0));
    }
}

#[cfg(test)]
mod tests {
    use super::sweep;
    use eframe::egui::vec2;
    use std::f32::consts::{FRAC_PI_2, PI};

    #[test]
    fn the_arc_goes_the_way_that_was_measured() {
        let (right, up, left) = (vec2(1.0, 0.0), vec2(0.0, -1.0), vec2(-1.0, 0.001));
        assert!((sweep(right, up, true) - FRAC_PI_2).abs() < 1e-6);
        assert!((sweep(up, right, false) + FRAC_PI_2).abs() < 1e-6);
        assert!(sweep(right, left, true) > PI && sweep(right, left, false) > -PI);
        // Rounding must not make a whole turn of nothing.
        assert!(sweep(right, vec2(1.0, 1e-6), true).abs() < 1e-3);
    }
}
