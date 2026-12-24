//! The drawing itself, as SVG.

use super::axis::{Axis, Tick};
use super::words::{equation, escaped, fitted, paragraph, width, wrapped};
use super::{FitValue, Graph, GraphError, Kind, Point, curve, points};
use crate::export::{explanations, warnings};
use crate::table::{Column, Decimal, Table, notes_of, superscript, with_unit};
use std::fmt::Write;

pub(super) const WIDTH: f64 = 800.0;
const PLOT_HEIGHT: f64 = 440.0;
const MARGIN: f64 = 18.0;
const TITLE: f64 = 20.0;
const HEADING: f64 = 18.0;
const SMALL: f64 = 15.0;
/// Room for a sample of a marker or line in front of its description.
const SAMPLE: f64 = 36.0;

// Dark points, a mid-tone line and pale crosses stay apart in black and white, and a
// triangle is hollow. The hues are told apart with every common kind of colour blindness (Okabe and
// Ito 2008), and the shapes differ as well.
const POINT: &str = "#00324d";
const BAR: &str = "#5b7a8c";
const LINE: &str = "#d55e00";
const LEFT_OUT: &str = "#8a8a8a";
const TO_CHECK: &str = "#9c2a6e";

pub(super) struct Drawing {
    pub svg: String,
    /// It is always [`WIDTH`] wide.
    pub height: f64,
}

/// The graph as a drawing that stays sharp at any size.
pub fn svg(table: &Table, graph: &Graph, decimal: Decimal) -> Result<String, GraphError> {
    drawing(table, graph, decimal).map(|drawing| drawing.svg)
}

pub(super) fn drawing(
    table: &Table,
    graph: &Graph,
    decimal: Decimal,
) -> Result<Drawing, GraphError> {
    let points = points(table, graph)?;
    let curve = curve(graph)?;
    let (x_column, y_column) = (table.column(graph.x)?, table.column(graph.y)?);
    let (low, high) = extent(points.iter().map(|p| p.y), curve.iter().map(|c| c.1));
    let y = Axis::new(low, high, decimal, |_| true).ok_or(GraphError::ImpossibleSize)?;
    let left = MARGIN + 1.5 * HEADING + widest(&y.ticks) + 12.0;
    let right = WIDTH - 2.0 * MARGIN;

    let (low, high) = extent(points.iter().map(|p| p.x), curve.iter().map(|c| c.0));
    let room = right - left;
    let fit = |t: &[Tick]| 1.3 * widest(t) * (t.len() - 1) as f64 <= room;
    let x = Axis::new(low, high, decimal, fit).ok_or(GraphError::ImpossibleSize)?;

    let mut body = String::new();
    let about = About {
        brief: &table.coverage().brief,
        notes: notes_of([x_column, y_column]),
    };
    let top = header(&mut body, graph, &points, &about, decimal);
    let frame = Frame {
        left,
        right,
        top,
        bottom: top + PLOT_HEIGHT,
        x,
        y,
    };
    frame.draw_axes(&mut body, x_column, y_column);
    frame.draw_points(&mut body, &points);
    frame.draw_curve(&mut body, curve, &points);
    let height = frame.bottom + 2.0 * HEADING + SMALL + MARGIN;
    let about = match graph.title.trim() {
        "" => format!("{} against {}", y_column.heading(), x_column.heading()),
        title => title.to_owned(),
    };
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{WIDTH}\" height=\"{height}\" \
         viewBox=\"0 0 {WIDTH} {height}\" role=\"img\" fill=\"none\" \
         font-family=\"DejaVu Sans, Verdana, Arial, sans-serif\">\n\
         <title>{}</title>\n\
         <rect width=\"{WIDTH}\" height=\"{height}\" fill=\"#ffffff\"/>\n{body}</svg>\n",
        escaped(&about)
    );
    Ok(Drawing { svg, height })
}

/// Smallest and largest of the points with their error bars, and of the line.
fn extent(
    points: impl Iterator<Item = crate::table::Value>,
    curve: impl Iterator<Item = f64>,
) -> (f64, f64) {
    points
        .map(|v| (v.value(), v.half().unwrap_or(0.0)))
        .chain(curve.map(|c| (c, 0.0)))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), (v, h)| {
            (low.min(v - h), high.max(v + h))
        })
}

fn widest(ticks: &[Tick]) -> f64 {
    let widths = ticks.iter().map(|t| width(&t.label, SMALL));
    widths.fold(0.0, f64::max)
}

fn text(body: &mut String, words: &str, size: f64, (x, y): (f64, f64), more: &str) {
    let words = escaped(words);
    let _ = writeln!(
        body,
        "<text x=\"{x:.2}\" y=\"{y:.2}\" font-size=\"{size:.2}\" fill=\"#111111\"{more}>{words}</text>"
    );
}

const MIDDLE: &str = " text-anchor=\"middle\"";

#[derive(Clone, Copy)]
enum Sample {
    Mark(Kind),
    Line,
    Nothing,
}

/// What to say about the numbers themselves.
struct About<'a> {
    /// What the uncertainties do not cover. It is only said where there are any.
    brief: &'a str,
    /// Those of the two columns.
    notes: Vec<&'a str>,
}

/// Title, what each mark means, and the values found by the fit. Kept above the
/// graph, where they cannot cover a point. Returns where the graph may start.
fn header(
    body: &mut String,
    graph: &Graph,
    points: &[Point],
    about: &About,
    decimal: Decimal,
) -> f64 {
    let room = WIDTH - 2.0 * MARGIN;
    let mut y = MARGIN;
    for line in paragraph(&graph.title, TITLE, room) {
        y += 1.3 * TITLE;
        let size = fitted(&line, TITLE, room);
        text(body, &line, size, (WIDTH / 2.0, y - 0.3 * TITLE), MIDDLE);
    }
    for group in key(graph, points, about, decimal) {
        let widths: Vec<f64> = group
            .iter()
            .map(|(s, t)| s.room() + width(t, SMALL))
            .collect();
        for line in wrapped(&widths, 1.6 * SMALL, room) {
            y += 1.6 * SMALL;
            let mut x = MARGIN;
            for index in line {
                let (sample, words) = &group[index];
                sample.draw(body, x, y - 0.35 * SMALL);
                let left = room - sample.room();
                let size = fitted(words, SMALL, left);
                text(body, words, size, (x + sample.room(), y), "");
                x += widths[index] + 1.6 * SMALL;
            }
        }
    }
    y + 1.4 * SMALL
}

/// Pieces of the key. Each group starts on a new line.
fn key(
    graph: &Graph,
    points: &[Point],
    about: &About,
    decimal: Decimal,
) -> Vec<Vec<(Sample, String)>> {
    let mut marks = vec![(Sample::Mark(Kind::Measured), "Measured".to_owned())];
    for (kind, name) in [(Kind::ToCheck, "To check"), (Kind::LeftOut, "Left out")] {
        let count = points.iter().filter(|p| p.kind == kind).count();
        if count > 0 {
            marks.push((Sample::Mark(kind), format!("{name} ({count})")));
        }
    }
    let mut values = Vec::new();
    if let Some(fit) = &graph.best_fit {
        marks.push((Sample::Line, fit.label()));
        for v in &fit.values {
            let words = format!("{} = {}", equation(&v.symbol), amount(v, decimal));
            values.push((Sample::Nothing, words));
        }
    }
    let bars = points.iter().any(|p| p.x.half().or(p.y.half()).is_some());
    let spreads = values.iter().any(|(_, words)| words.contains('±'));
    let note = match (bars, spreads) {
        (true, true) => "Error bars and ± show 95 % intervals.",
        (true, false) => "Error bars show 95 % intervals.",
        (false, true) => "± shows a 95 % interval.",
        (false, false) => "",
    };
    let fit = graph.best_fit.as_ref();
    let doubts = fit.map_or(&[][..], |fit| &fit.doubts);
    let others = fit.map_or(&[][..], |fit| &fit.warnings);
    let mut groups = vec![marks, values];
    groups.extend(sentences(warnings(doubts, others)));
    let fitted = graph.best_fit.iter().flat_map(|fit| &fit.values);
    if bars || fitted.map(|v| v.value.half()).any(|half| half.is_some()) {
        groups.extend(sentences(vec![note.to_owned(), about.brief.to_owned()]));
    }
    groups.extend(sentences(
        about.notes.iter().map(|&note| note.into()).collect(),
    ));
    groups.extend(sentences(explanations(doubts)));
    groups
}

/// `(1.234 ± 0.012) m`, with a true minus sign.
fn amount(found: &FitValue, decimal: Decimal) -> String {
    let unit = crate::table::unit_text(&found.unit);
    if found.value.is_at_least() {
        let text = found.value.with_unit(decimal, &unit);
        return match text.strip_prefix('-') {
            Some(size) => format!("−{size}"),
            None => text,
        };
    }
    let number = found.value.rounded(decimal).replace('-', "−");
    let text = match number.contains('±') && !number.starts_with('(') {
        true => format!("({number}) {unit}"),
        false => format!("{number} {unit}"),
    };
    text.trim_end().to_owned()
}

/// Long texts, split so that they keep their size.
fn sentences(texts: Vec<String>) -> impl Iterator<Item = Vec<(Sample, String)>> {
    let lines = texts
        .into_iter()
        .flat_map(|text| paragraph(&text, SMALL, WIDTH - 2.0 * MARGIN));
    lines.map(|line| vec![(Sample::Nothing, line)])
}

impl Sample {
    fn room(self) -> f64 {
        match self {
            Self::Nothing => 0.0,
            _ => SAMPLE,
        }
    }

    fn draw(self, body: &mut String, x: f64, y: f64) {
        let middle = x + 0.4 * SAMPLE;
        match self {
            Self::Mark(kind) => kind.draw(body, middle, y, 4.5),
            Self::Line => {
                let end = x + 0.8 * SAMPLE;
                let _ = writeln!(
                    body,
                    "<path d=\"M{x:.2} {y:.2}H{end:.2}\" stroke=\"{LINE}\" stroke-width=\"2.5\"/>"
                );
            }
            Self::Nothing => {}
        }
    }
}

impl Kind {
    fn draw(self, body: &mut String, x: f64, y: f64, r: f64) {
        match self {
            Self::Measured => dot(body, x, y, r),
            Self::ToCheck => triangle(body, x, y, r),
            Self::LeftOut => cross(body, x, y, r),
        }
    }

    fn bar_color(self) -> &'static str {
        match self {
            Self::LeftOut => "#b5b5b5",
            _ => BAR,
        }
    }
}

/// White inside, and never so small that it fills up and looks like a dot.
fn triangle(body: &mut String, x: f64, y: f64, r: f64) {
    let r = 1.3 * r.max(3.5);
    let (top, side) = (y - 1.1 * r, 2.0 * r);
    let down = 1.8 * r;
    let _ = writeln!(
        body,
        "<path d=\"M{x:.2} {top:.2}l{r:.2} {down:.2}h-{side:.2}Z\" fill=\"#ffffff\" \
         stroke=\"{TO_CHECK}\" stroke-width=\"1.6\"/>"
    );
}

fn dot(body: &mut String, x: f64, y: f64, r: f64) {
    let _ = writeln!(
        body,
        "<circle cx=\"{x:.2}\" cy=\"{y:.2}\" r=\"{r:.2}\" fill=\"{POINT}\"/>"
    );
}

fn cross(body: &mut String, x: f64, y: f64, r: f64) {
    let (l, t, d) = (x - r, y - r, 2.0 * r);
    let b = y + r;
    let _ = writeln!(
        body,
        "<path d=\"M{l:.2} {t:.2}l{d:.2} {d:.2}M{l:.2} {b:.2}l{d:.2} -{d:.2}\" \
         stroke=\"{LEFT_OUT}\" stroke-width=\"2\"/>"
    );
}

struct Frame {
    left: f64,
    right: f64,
    top: f64,
    bottom: f64,
    x: Axis,
    y: Axis,
}

impl Frame {
    fn across(&self, x: f64) -> f64 {
        self.left + self.x.along(x) * (self.right - self.left)
    }

    fn up(&self, y: f64) -> f64 {
        self.bottom - self.y.along(y) * (self.bottom - self.top)
    }

    fn draw_axes(&self, body: &mut String, x_column: &Column, y_column: &Column) {
        let (left, right, top, bottom) = (self.left, self.right, self.top, self.bottom);
        for tick in &self.x.ticks {
            let x = self.across(tick.at);
            self.grid_line(body, tick, format!("M{x:.2} {top:.2}V{bottom:.2}"));
            text(body, &tick.label, SMALL, (x, bottom + 1.5 * SMALL), MIDDLE);
        }
        for tick in &self.y.ticks {
            let y = self.up(tick.at);
            self.grid_line(body, tick, format!("M{left:.2} {y:.2}H{right:.2}"));
            let at = (left - 9.0, y + 0.36 * SMALL);
            text(body, &tick.label, SMALL, at, " text-anchor=\"end\"");
        }
        let _ = writeln!(
            body,
            "<path d=\"M{left:.2} {top:.2}V{bottom:.2}H{right:.2}\" stroke=\"#111111\" stroke-width=\"1.5\"/>"
        );
        let heading = heading(x_column, self.x.power);
        let size = fitted(&heading, HEADING, right - left);
        let at = ((left + right) / 2.0, bottom + 1.5 * SMALL + 1.6 * HEADING);
        text(body, &heading, size, at, MIDDLE);
        let heading = self::heading(y_column, self.y.power);
        let size = fitted(&heading, HEADING, bottom - top);
        let (x, y) = (MARGIN + 0.7 * HEADING, (top + bottom) / 2.0);
        let turned = format!("{MIDDLE} transform=\"rotate(-90 {x:.2} {y:.2})\"");
        text(body, &heading, size, (x, y), &turned);
    }

    /// The line at zero is darker, because it is where something changes sign.
    fn grid_line(&self, body: &mut String, tick: &Tick, path: String) {
        let color = if tick.at == 0.0 { "#9a9a9a" } else { "#dedede" };
        let _ = writeln!(body, "<path d=\"{path}\" stroke=\"{color}\"/>");
    }

    /// Smaller marks where there are many, so that they stay separate.
    fn mark_size(&self, points: &[Point]) -> f64 {
        let spacing = (self.right - self.left) / points.len() as f64;
        (0.4 * spacing).clamp(1.8, 4.5)
    }

    fn draw_points(&self, body: &mut String, points: &[Point]) {
        let size = self.mark_size(points);
        for kind in [Kind::LeftOut, Kind::Measured, Kind::ToCheck] {
            let group = || points.iter().filter(|p| p.kind == kind);
            let bars: String = group().map(|p| self.bars(p, size)).collect();
            let color = kind.bar_color();
            if !bars.is_empty() {
                let _ = writeln!(
                    body,
                    "<path d=\"{bars}\" stroke=\"{color}\" stroke-width=\"1.2\"/>"
                );
            }
            for p in group() {
                let (x, y) = (self.across(p.x.value()), self.up(p.y.value()));
                kind.draw(body, x, y, size);
            }
        }
    }

    fn bars(&self, point: &Point, size: f64) -> String {
        let (x, y) = (self.across(point.x.value()), self.up(point.y.value()));
        let (cap, whole) = (0.8 * size, 1.6 * size);
        let mut path = String::new();
        if let Some(half) = point.y.half() {
            let (low, high) = (
                self.up(point.y.value() - half),
                self.up(point.y.value() + half),
            );
            let l = x - cap;
            let _ = write!(
                path,
                "M{x:.2} {low:.2}V{high:.2}M{l:.2} {low:.2}h{whole:.2}M{l:.2} {high:.2}h{whole:.2}"
            );
        }
        if let Some(half) = point.x.half() {
            let (low, high) = (
                self.across(point.x.value() - half),
                self.across(point.x.value() + half),
            );
            let t = y - cap;
            let _ = write!(
                path,
                "M{low:.2} {y:.2}H{high:.2}M{low:.2} {t:.2}v{whole:.2}M{high:.2} {t:.2}v{whole:.2}"
            );
        }
        path
    }

    fn draw_curve(&self, body: &mut String, curve: &[(f64, f64)], points: &[Point]) {
        if curve.is_empty() {
            return;
        }
        // A thick line would hide small marks.
        let thickness = 0.8 + 0.4 * self.mark_size(points);
        let points: Vec<String> = curve
            .iter()
            .map(|&(x, y)| format!("{:.2},{:.2}", self.across(x), self.up(y)))
            .collect();
        let _ = writeln!(
            body,
            "<polyline points=\"{}\" stroke=\"{LINE}\" stroke-width=\"{thickness:.2}\" stroke-linejoin=\"round\"/>",
            points.join(" ")
        );
    }
}

fn heading(column: &Column, power: i32) -> String {
    match power {
        0 => column.heading(),
        n => with_unit(
            column.label(),
            &format!("10{} {}", superscript(n), column.unit),
        ),
    }
}
