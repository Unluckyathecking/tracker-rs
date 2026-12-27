//! What of a line from a tool is on the graph.

use super::NamedLine;
use super::axis::Axis;

/// Parts of a line that can be seen, each a chain of places from 0 to 1 along both axes.
pub(super) type Parts = Vec<Vec<[f64; 2]>>;

/// A line may leave the graph and come back. What is outside is cut off here and not only
/// hidden, as dashes a long way outside would take for ever, or there would be none at all.
pub(super) fn seen(line: &NamedLine, x: &Axis, y: &Axis) -> Parts {
    on_graph(line.pieces(), x, y)
}

/// The same for pieces that have no name.
pub(super) fn on_graph<'a>(
    pieces: impl Iterator<Item = &'a [[f64; 2]]>,
    x: &Axis,
    y: &Axis,
) -> Parts {
    let mut parts = Parts::new();
    for piece in pieces {
        let mut is_joined = false;
        for pair in piece.windows(2) {
            let at = |[across, up]: [f64; 2]| [x.along(across), y.along(up)];
            let Some([from, to]) = cut(at(pair[0]), at(pair[1])) else {
                is_joined = false;
                continue;
            };
            match parts.last_mut() {
                Some(part) if is_joined && part.last() == Some(&from) => part.push(to),
                _ => parts.push(vec![from, to]),
            }
            is_joined = true;
        }
    }
    parts
}

/// What of a straight piece is on the graph.
fn cut(from: [f64; 2], to: [f64; 2]) -> Option<[[f64; 2]; 2]> {
    let (mut first, mut last) = (0.0_f64, 1.0_f64);
    for (at, end) in from.into_iter().zip(to) {
        let by = end - at;
        if !by.is_finite() || (by == 0.0 && !(0.0..=1.0).contains(&at)) {
            return None;
        }
        if by != 0.0 {
            let (a, b) = (-at / by, (1.0 - at) / by);
            first = first.max(a.min(b));
            last = last.min(a.max(b));
        }
    }
    let place = |part: f64| match part {
        0.0 => from,
        1.0 => to,
        _ => [0, 1].map(|k| (from[k] + part * (to[k] - from[k])).clamp(0.0, 1.0)),
    };
    (first < last).then(|| [place(first), place(last)])
}
