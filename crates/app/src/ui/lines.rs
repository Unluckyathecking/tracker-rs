//! Lines that tools add to the graph for what nobody measured.

use super::plugin::GraphLine;
use super::theme::palette;
use crate::model::Dot;
use eframe::egui::{Align2, FontId, Painter, Pos2, Rect, Shape, Stroke, Ui, vec2};
use egui_plot::{PlotPoint, PlotTransform};

/// Values that the graph has to have room for besides its points. A line far away from
/// them may not press them flat.
pub fn room(dots: &[Dot], lines: &[GraphLine]) -> Vec<f64> {
    let ends = dots.iter().map(Dot::interval);
    let (low, high) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), (a, b)| {
        (low.min(a), high.max(b))
    });
    let far = high - low;
    if !far.is_finite() {
        return Vec::new();
    }
    let values = lines.iter().flat_map(|line| &line.points).map(|p| p[1]);
    let values = values.filter(|value| value.is_finite());
    let values = values.map(|value| value.clamp(low - far, high + far));
    let lowest = values.clone().reduce(f64::min);
    lowest.into_iter().chain(values.reduce(f64::max)).collect()
}

/// Over the points, as it has gaps to see them through.
pub fn draw(ui: &Ui, transform: &PlotTransform, lines: &[GraphLine]) {
    let ink = palette(ui).ink;
    let frame = *transform.frame();
    let painter = ui.painter_at(frame);
    for line in lines {
        let at = |p: &[f64; 2]| transform.position_from_point(&PlotPoint::new(p[0], p[1]));
        let points: Vec<Pos2> = line.points.iter().map(at).collect();
        let parts = inside(&points, frame.expand(4.0));
        painter.extend(dashed(&parts, Stroke::new(1.8, ink), 7.0, 4.0));
        if let Some(end) = parts.last().and_then(|part| part.last()) {
            name(&painter, frame, *end, &line.name, ui);
        }
    }
}

/// More than any line has that somebody can still follow with their eyes.
const MOST_DASHES: f32 = 3000.0;

/// Dashes along the parts of a line, with gaps between them. They are longer on a line that
/// goes to and fro so often that it would take a long time to draw.
pub fn dashed(parts: &[Vec<Pos2>], stroke: Stroke, dash: f32, gap: f32) -> Vec<Shape> {
    let pieces = parts.iter().flat_map(|part| part.windows(2));
    let length: f32 = pieces.map(|pair| pair[0].distance(pair[1])).sum();
    let longer = (length / (dash + gap) / MOST_DASHES).max(1.0);
    let part = |part| Shape::dashed_line(part, stroke, dash * longer, gap * longer);
    parts.iter().flat_map(|points| part(points)).collect()
}

/// The parts of a line that can be seen, as dashes a long way outside would take for ever.
fn inside(points: &[Pos2], frame: Rect) -> Vec<Vec<Pos2>> {
    let mut parts: Vec<Vec<Pos2>> = Vec::new();
    for pair in points.windows(2) {
        let Some([from, to]) = cut(pair[0], pair[1], frame) else {
            continue;
        };
        match parts.last_mut() {
            Some(part) if part.last() == Some(&from) => part.push(to),
            _ => parts.push(vec![from, to]),
        }
    }
    parts
}

/// What of a straight piece is in the frame.
fn cut(from: Pos2, to: Pos2, frame: Rect) -> Option<[Pos2; 2]> {
    if !(from.is_finite() && to.is_finite()) {
        return None;
    }
    let by = to - from;
    let (mut first, mut last) = (0.0_f32, 1.0_f32);
    for (at, by, low, high) in [
        (from.x, by.x, frame.left(), frame.right()),
        (from.y, by.y, frame.top(), frame.bottom()),
    ] {
        if by == 0.0 {
            if !(low..=high).contains(&at) {
                return None;
            }
            continue;
        }
        let (a, b) = ((low - at) / by, (high - at) / by);
        first = first.max(a.min(b));
        last = last.min(a.max(b));
    }
    if first > last {
        return None;
    }
    let place = |part: f32| match part {
        0.0 => from,
        1.0 => to,
        _ => from + part * by,
    };
    Some([place(first), place(last)])
}

/// Above the end of the line, or below it if there is no room.
fn name(painter: &Painter, frame: Rect, end: Pos2, name: &str, ui: &Ui) {
    let p = palette(ui);
    let text = painter.layout_no_wrap(name.into(), FontId::proportional(13.0), p.ink);
    let size = text.size() + vec2(8.0, 2.0);
    let above = end.y - 8.0 - size.y;
    let top = if above < frame.top() {
        end.y + 8.0
    } else {
        above
    };
    let left = (end.x - size.x).clamp(frame.left(), (frame.right() - size.x).max(frame.left()));
    let plate = Rect::from_min_size(Pos2::new(left, top), size);
    painter.rect_filled(plate, 3.0, p.panel.gamma_multiply(0.85));
    let at = Align2::CENTER_CENTER.align_size_within_rect(text.size(), plate);
    painter.galley(at.min, text, p.ink);
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    fn dot(value: f64) -> Dot {
        Dot {
            frame: 0,
            time: 0.0,
            value,
            sigma: 0.0,
            by_hand: false,
            to_check: false,
        }
    }

    #[test]
    fn a_line_far_away_does_not_press_the_points_flat() {
        let line = |values: &[f64]| GraphLine {
            name: "Line".into(),
            points: values.iter().map(|v| [0.0, *v]).collect(),
        };
        let dots = [dot(1.0), dot(3.0)];
        assert_eq!(room(&dots, &[line(&[0.5, 1e9])]), [0.5, 5.0]);
        assert_eq!(room(&dots, &[line(&[-1e9, f64::NAN])]), [-1.0, -1.0]);
        assert!(room(&dots, &[]).is_empty());
        assert!(room(&[], &[line(&[1.0])]).is_empty());
    }

    #[test]
    fn a_line_to_and_fro_has_no_dashes_without_end() {
        let stroke = Stroke::new(1.0, eframe::egui::Color32::WHITE);
        let zigzag = |points: usize| {
            let at = |k: usize| pos2(0.1 * k as f32, 400.0 * (k % 2) as f32);
            vec![(0..points).map(at).collect::<Vec<_>>()]
        };
        let begun = std::time::Instant::now();
        let many = dashed(&zigzag(9000), stroke, 7.0, 4.0).len();
        println!("PASSMARK {many} dashes in {:?}", begun.elapsed());
        // A dash across a corner is in two pieces.
        assert!(many < 9000 + 2 * 3000, "{many}");
        // Others stay as they are.
        assert_eq!(
            dashed(&zigzag(5), stroke, 7.0, 4.0),
            Shape::dashed_line(&zigzag(5)[0], stroke, 7.0, 4.0)
        );
    }

    #[test]
    fn only_what_is_in_the_frame_is_drawn() {
        let frame = Rect::from_min_max(pos2(0.0, 0.0), pos2(10.0, 10.0));
        let points = [
            pos2(1.0, 5.0),
            pos2(3.0, 5.0),
            pos2(3.0, 1e7),
            pos2(8.0, 1e7),
            pos2(8.0, 5.0),
            pos2(f32::NAN, 5.0),
        ];
        let parts = inside(&points, frame);
        assert_eq!(parts.len(), 2, "{parts:?}");
        assert_eq!(parts[0][..2], [pos2(1.0, 5.0), pos2(3.0, 5.0)]);
        let all = parts.iter().flatten();
        assert!(
            all.clone().all(|p| frame.expand(0.6).contains(*p)),
            "{parts:?}"
        );
        // One that crosses the frame from side to side has no end in it.
        let across = [pos2(-1e6, 5.0), pos2(1e6, 5.0)];
        assert_eq!(inside(&across, frame).len(), 1);
    }
}
