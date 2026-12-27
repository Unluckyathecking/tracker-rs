//! The drawing itself, as SVG.

use super::axis::{Axis, Tick};
use super::lines::{Parts, on_graph, seen};
use super::marks::{Shape, colour, colour_of_bars};
use super::picture::{Kind, Set, short};
use super::words::{equation, escaped, fitted, paragraph, width, wrapped};
use super::{FitValue, GraphError, NamedLine, Part, Picture, Point};
use crate::notation::Style;
use crate::table::{Value, unit_text};
use std::fmt::Write;

pub(super) const WIDTH: f64 = 800.0;
const PLOT_HEIGHT: f64 = 440.0;
const MARGIN: f64 = 18.0;
const TITLE: f64 = 20.0;
const HEADING: f64 = 18.0;
const SMALL: f64 = 15.0;
/// Room for a sample of a marker or line in front of its description.
const SAMPLE: f64 = 36.0;

/// Of the curve that was fitted, and of lines from tools.
const LINE: &str = "#d55e00";
const NAMED: &str = "#111111";
/// How the lines of tools are broken, so that nobody needs to see their colours.
const DASHES: [&str; 4] = ["9 5", "2 4", "14 4 2 4", "5 3"];

pub(super) struct Drawing {
    pub svg: String,
    /// It is always [`WIDTH`] wide.
    pub height: f64,
}

pub(super) fn drawing(picture: &Picture) -> Result<Drawing, GraphError> {
    drawn(&picture.shown())
}

fn drawn(picture: &Picture) -> Result<Drawing, GraphError> {
    let style = picture.notation.style;
    let points = || picture.sets.iter().flat_map(|set| &set.points);
    let curve = picture.curve.as_ref().map_or(&[][..], |c| &c.points);
    // A tool may have no value for some of the times.
    let lines = || picture.lines.iter().flat_map(NamedLine::pieces).flatten();
    let ends = extent(points().map(|p| p.y), curve.iter().map(|c| c.1));
    let (low, high) = with_room(ends, lines().map(|at| at[1]));
    let y = match picture.limits[1] {
        Some(ends) => Axis::between(ends, style, |_| true),
        None => Axis::new(low, high, style, |_| true),
    };
    let y = y.ok_or(GraphError::ImpossibleSize)?;
    let left = MARGIN + 1.5 * HEADING + widest(&y.ticks) + 12.0;
    let right = WIDTH - 2.0 * MARGIN;

    let ends = extent(points().map(|p| p.x), curve.iter().map(|c| c.0));
    let (low, high) = with_room(ends, lines().map(|at| at[0]));
    let room = right - left;
    let fit = |t: &[Tick]| 1.3 * widest(t) * (t.len() - 1) as f64 <= room;
    let x = match picture.limits[0] {
        Some(ends) => Axis::between(ends, style, fit),
        None => Axis::new(low, high, style, fit),
    };
    let x = x.ok_or(GraphError::ImpossibleSize)?;
    let seen_only;
    let picture = match picture.limits {
        [None, None] => picture,
        _ => {
            seen_only = picture.in_view(&x, &y);
            &seen_only
        }
    };
    let points = || picture.sets.iter().flat_map(|set| &set.points);

    // One that is nowhere on the graph has no place in the key either.
    let lines = picture.lines.iter();
    let lines = lines.map(|line| (line.name.as_str(), seen(line, &x, &y)));
    let lines: Vec<(&str, Parts)> = lines.filter(|(_, parts)| !parts.is_empty()).collect();
    let names: Vec<&str> = lines.iter().map(|(name, _)| *name).collect();

    let mut body = String::new();
    let top = header(&mut body, picture, &names);
    let frame = Frame {
        left,
        right,
        top,
        bottom: top + PLOT_HEIGHT,
        x,
        y,
    };
    if let Some(part) = &picture.part {
        frame.shade(&mut body, part);
    }
    frame.draw_axes(&mut body, picture);
    let size = frame.mark_size(points().count() / picture.sets.len().max(1));
    if let Some(part) = &picture.part {
        frame.draw_ends(&mut body, part);
    }
    for set in &picture.sets {
        frame.draw_points(&mut body, set, size);
    }
    if picture.limits == [None; 2] {
        frame.draw_curve(&mut body, curve, size);
    } else {
        let curve: Vec<[f64; 2]> = curve.iter().map(|&(x, y)| [x, y]).collect();
        for part in on_graph([&curve[..]].into_iter(), &frame.x, &frame.y) {
            let ends = |axis: &Axis, part: f64| axis.low + part * (axis.high - axis.low);
            let part = part.iter();
            let part = part.map(|[x, y]| (ends(&frame.x, *x), ends(&frame.y, *y)));
            frame.draw_curve(&mut body, &part.collect::<Vec<_>>(), size);
        }
    }
    frame.draw_lines(&mut body, &lines);
    let below = frame.bottom + 2.0 * HEADING + SMALL + MARGIN;
    let height = footer(&mut body, picture, below);
    let about = match picture.title.trim() {
        "" => format!(
            "{} against {}",
            picture.up.heading(0),
            picture.across.heading(0)
        ),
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

/// Lines from tools may go on past the points, but not so far that nobody can see the
/// points any more. The rest of such a line is cut off.
fn with_room((low, high): (f64, f64), lines: impl Iterator<Item = f64>) -> (f64, f64) {
    let spread = match high - low {
        0.0 => 0.1 * high.abs(),
        spread => spread,
    };
    let least = low - spread;
    let most = high + spread;
    lines.fold((low, high), |(low, high), at| {
        (low.min(at.max(least)), high.max(at.min(most)))
    })
}

/// Smallest and largest of the points with their error bars, and of the line.
fn extent(points: impl Iterator<Item = Value>, curve: impl Iterator<Item = f64>) -> (f64, f64) {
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

/// What stands in front of a description.
#[derive(Clone, Copy)]
enum Sample {
    Mark(Shape, usize),
    /// A colour, and how the line is broken.
    Line(&'static str, Option<&'static str>),
    Shade,
    Nothing,
}

type Piece = (Sample, String);

/// Title, what each mark means, and the values that were found. Kept above the graph,
/// where they cannot cover a point. Returns where the graph may start.
fn header(body: &mut String, picture: &Picture, lines: &[&str]) -> f64 {
    let room = WIDTH - 2.0 * MARGIN;
    let mut y = MARGIN;
    for line in paragraph(&picture.title, TITLE, room) {
        y += 1.3 * TITLE;
        let size = fitted(&line, TITLE, room);
        text(body, &line, size, (WIDTH / 2.0, y - 0.3 * TITLE), MIDDLE);
    }
    for group in key(picture, lines) {
        y = pieces(body, &group, y);
    }
    if !picture.about.is_below {
        for line in lines_about(picture) {
            y += 1.6 * SMALL;
            sentence(body, &line, y);
        }
    }
    y + 1.4 * SMALL
}

/// Smaller only if a single word is longer than the line.
fn sentence(body: &mut String, line: &str, y: f64) {
    let size = fitted(line, SMALL, WIDTH - 2.0 * MARGIN);
    text(body, line, size, (MARGIN, y), "");
}

/// Pieces beside each other, on as many lines as they need. Returns where the next may go.
fn pieces(body: &mut String, group: &[Piece], mut y: f64) -> f64 {
    let room = WIDTH - 2.0 * MARGIN;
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
    y
}

/// Pieces of the key. Each group starts on a new line. `lines` are the names of those that
/// tools have drawn.
fn key(picture: &Picture, lines: &[&str]) -> Vec<Vec<Piece>> {
    let mut sets: Vec<&Set> = picture.sets.iter().collect();
    sets.sort_by_key(|set| set.place);
    let mut kinds: Vec<(Shape, usize, Kind)> = Vec::new();
    for set in &sets {
        for (shape, kind) in set.kinds() {
            let same = kinds.iter_mut().find_map(|(.., told)| {
                let both = told.with(&kind)?;
                Some((told, both))
            });
            match same {
                Some((told, both)) => *told = both,
                None => {
                    // Those of any other kind look the same for all of them.
                    let is_own = sets.len() == 1 || matches!(kind, Kind::Own(_));
                    kinds.push((shape, if is_own { set.look } else { 0 }, kind));
                }
            }
        }
    }
    // After all the objects, as they are about any of them.
    kinds.sort_by_key(|(.., kind)| !matches!(kind, Kind::Own(_)));
    let marks = kinds.into_iter();
    let marks = marks.map(|(shape, look, kind)| (Sample::Mark(shape, look), kind.words()));
    let mut marks: Vec<Piece> = marks.collect();
    let mut values = Vec::new();
    if let Some(curve) = &picture.curve {
        marks.push((Sample::Line(LINE, None), curve.label.clone()));
        for v in &curve.values {
            let words = format!(
                "{} = {}",
                equation(&v.symbol),
                amount(v, picture.notation.style)
            );
            values.push((Sample::Nothing, words));
        }
    }
    let of = match picture.chosen.as_str() {
        "" => String::new(),
        name => format!("{}: ", short(name)),
    };
    let lines = lines.iter().zip(DASHES.iter().cycle());
    let lines = lines.map(|(name, dashes)| {
        let sample = Sample::Line(NAMED, Some(*dashes));
        (sample, format!("{of}{name} (not fitted)"))
    });
    marks.extend(lines);
    let read = picture.part.iter().flat_map(|part| part.readings.iter());
    let read = read.enumerate().map(|(k, words)| match k {
        0 => (Sample::Shade, format!("{of}{words}")),
        _ => (Sample::Nothing, words.clone()),
    });
    vec![marks, values, read.collect()]
}

/// What to know about the numbers: what may be wrong first, then what the uncertainties
/// stand for.
fn lines_about(picture: &Picture) -> Vec<String> {
    let about = &picture.about;
    let mut told: Vec<&str> = about.warnings.iter().map(String::as_str).collect();
    let after_warnings = told.len();
    told.extend(about.remarks.iter().map(String::as_str));

    let mut points = picture.sets.iter().flat_map(|set| &set.points);
    let bars = points.any(|p| p.x.half().or(p.y.half()).is_some());
    let fitted = picture.curve.iter().flat_map(|curve| &curve.values);
    let read = picture.part.iter().flat_map(|part| &part.readings);
    let mut read = read.filter(|words| words.contains('±'));
    let spreads = fitted.map(|v| v.value.half()).any(|half| half.is_some());
    let spreads = spreads || read.next().is_some();
    let note = match (bars, spreads) {
        (true, true) => {
            "Error bars and ± allow for small errors in placing the object and your marks."
        }
        (true, false) => "Error bars allow for small errors in placing the object and your marks.",
        (false, true) => "± allows for small errors in placing the object and your marks.",
        (false, false) => "",
    };
    if bars || spreads {
        told.push(note);
        // One may say all that another says, and more.
        let brief = about.brief.iter().enumerate().filter(|(k, brief)| {
            let mut others = about.brief.iter().enumerate();
            !others
                .any(|(n, other)| n != *k && other.contains(*brief) && (other != *brief || n < *k))
        });
        told.extend(brief.map(|(_, brief)| brief.as_str()));
    }
    told.extend(about.notes.iter().map(String::as_str));
    let of_part = picture.part.iter().flat_map(|part| &part.warnings);
    let is_new = |text: &&String| {
        let mut others = told.iter().copied();
        !others.any(|told| told.contains(text.as_str())) && !about.passed_over.contains(text)
    };
    let of_part: Vec<&str> = of_part.filter(is_new).map(String::as_str).collect();
    told.splice(after_warnings..after_warnings, of_part);

    let lines = told.into_iter();
    lines
        .flat_map(|words| paragraph(words, SMALL, WIDTH - 2.0 * MARGIN))
        .collect()
}

/// The same under the graph, if it goes there. Returns how high the picture is.
fn footer(body: &mut String, picture: &Picture, below: f64) -> f64 {
    let mut y = below;
    if picture.about.is_below {
        for line in lines_about(picture) {
            sentence(body, &line, y + 0.6 * SMALL);
            y += 1.4 * SMALL;
        }
    }
    y
}

/// `(1.234 ± 0.012) m`, with a true minus sign.
fn amount(found: &FitValue, style: Style) -> String {
    let unit = unit_text(&found.unit);
    if found.value.is_not_known() {
        let text = found.value.styled(style, &unit);
        return match text.strip_prefix('-') {
            Some(size) => format!("−{size}"),
            None => text,
        };
    }
    let number = found.value.styled(style, "").replace('-', "−");
    let text = match number.contains('±') && !number.starts_with('(') {
        true => format!("({number}) {unit}"),
        false => format!("{number} {unit}"),
    };
    text.trim_end().to_owned()
}

impl Sample {
    fn room(self) -> f64 {
        match self {
            Self::Nothing => 0.0,
            _ => SAMPLE,
        }
    }

    fn draw(self, body: &mut String, x: f64, y: f64) {
        let end = x + 0.8 * SAMPLE;
        match self {
            Self::Mark(shape, look) => {
                shape.draw(body, (x + 0.4 * SAMPLE, y), 4.5, colour(look));
            }
            Self::Line(colour, dashes) => {
                let broken = broken(dashes);
                let _ = writeln!(
                    body,
                    "<path d=\"M{x:.2} {y:.2}H{end:.2}\" stroke=\"{colour}\" stroke-width=\"2.5\"{broken}/>"
                );
            }
            Self::Shade => {
                let (t, w) = (y - 6.0, 0.8 * SAMPLE);
                let _ = writeln!(
                    body,
                    "<rect x=\"{x:.2}\" y=\"{t:.2}\" width=\"{w:.2}\" height=\"12\" {SHADE} \
                     {EDGE}/>"
                );
            }
            Self::Nothing => {}
        }
    }
}

fn broken(dashes: Option<&str>) -> String {
    dashes.map_or(String::new(), |dashes| {
        format!(" stroke-dasharray=\"{dashes}\"")
    })
}

/// Pale enough for points and lines on it, and with an edge that shows in any print.
const SHADE: &str = "fill=\"#e4ebef\"";
const EDGE: &str = "stroke=\"#5b7a8c\" stroke-width=\"1.2\"";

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

    fn draw_axes(&self, body: &mut String, picture: &Picture) {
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
        let heading = picture.across.heading(self.x.power);
        let size = fitted(&heading, HEADING, right - left);
        let at = ((left + right) / 2.0, bottom + 1.5 * SMALL + 1.6 * HEADING);
        text(body, &heading, size, at, MIDDLE);
        let heading = picture.up.heading(self.y.power);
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

    /// The bars of points this close would run together and hide the points.
    fn is_crowded(&self, count: usize) -> bool {
        (self.right - self.left) < 3.0 * count as f64
    }

    /// Smaller marks where there are many, so that they stay separate.
    fn mark_size(&self, count: usize) -> f64 {
        let spacing = (self.right - self.left) / count.max(1) as f64;
        (0.4 * spacing).clamp(1.8, 4.5)
    }

    fn draw_points(&self, body: &mut String, set: &Set, size: f64) {
        for left_out in [true, false] {
            let group = || set.points.iter().filter(|p| p.left_out == left_out);
            let bars: String = group().map(|p| self.bars(p, size)).collect();
            let color = match left_out {
                true => "#b5b5b5",
                false => colour_of_bars(set.look),
            };
            let paler = match self.is_crowded(set.points.len()) {
                true => " stroke-opacity=\"0.35\"",
                false => "",
            };
            if !bars.is_empty() {
                let _ = writeln!(
                    body,
                    "<path d=\"{bars}\" stroke=\"{color}\" stroke-width=\"1.2\"{paler}/>"
                );
            }
            for p in group() {
                let at = (self.across(p.x.value()), self.up(p.y.value()));
                set.shape_of(p).draw(body, at, size, colour(set.look));
            }
        }
    }

    fn bars(&self, point: &Point, size: f64) -> String {
        let (x, y) = (self.across(point.x.value()), self.up(point.y.value()));
        let (cap, whole) = (0.8 * size, 1.6 * size);
        let mut path = String::new();
        // A bar that goes on past the end of an axis stops there, without its cap.
        if let Some(half) = point.y.half() {
            let ends = [-half, half].map(|by| self.up(point.y.value() + by));
            let [low, high] = ends.map(|end| end.clamp(self.top, self.bottom));
            let _ = write!(path, "M{x:.2} {low:.2}V{high:.2}");
            let l = x - cap;
            for (end, at) in ends.into_iter().zip([low, high]) {
                if (end - at).abs() < 0.01 {
                    let _ = write!(path, "M{l:.2} {at:.2}h{whole:.2}");
                }
            }
        }
        if let Some(half) = point.x.half() {
            let ends = [-half, half].map(|by| self.across(point.x.value() + by));
            let [low, high] = ends.map(|end| end.clamp(self.left, self.right));
            let _ = write!(path, "M{low:.2} {y:.2}H{high:.2}");
            let t = y - cap;
            for (end, at) in ends.into_iter().zip([low, high]) {
                if (end - at).abs() < 0.01 {
                    let _ = write!(path, "M{at:.2} {t:.2}v{whole:.2}");
                }
            }
        }
        path
    }

    fn draw_curve(&self, body: &mut String, curve: &[(f64, f64)], size: f64) {
        if curve.is_empty() {
            return;
        }
        // A thick line would hide small marks.
        let thickness = 0.8 + 0.4 * size;
        let points = self.polyline(curve.iter().copied());
        let _ = writeln!(
            body,
            "<polyline points=\"{points}\" stroke=\"{LINE}\" stroke-width=\"{thickness:.2}\" stroke-linejoin=\"round\"/>"
        );
    }

    fn polyline(&self, points: impl Iterator<Item = (f64, f64)>) -> String {
        let points = points.map(|(x, y)| format!("{:.2},{:.2}", self.across(x), self.up(y)));
        points.collect::<Vec<_>>().join(" ")
    }

    /// Over the points, as their gaps let them through.
    fn draw_lines(&self, body: &mut String, lines: &[(&str, Parts)]) {
        for ((_, parts), dashes) in lines.iter().zip(DASHES.iter().cycle()) {
            let broken = broken(Some(dashes));
            for part in parts {
                let points = part.iter().map(|[x, y]| {
                    let across = self.left + x * (self.right - self.left);
                    let up = self.bottom - y * (self.bottom - self.top);
                    format!("{across:.2},{up:.2}")
                });
                let points = points.collect::<Vec<_>>().join(" ");
                let _ = writeln!(
                    body,
                    "<polyline points=\"{points}\" stroke=\"{NAMED}\" stroke-width=\"2\"{broken}/>"
                );
            }
        }
    }

    /// Where the part is, as far as it is on the graph.
    fn part(&self, part: &Part) -> (f64, f64) {
        let (from, to) = part.between;
        let at = |x: f64| self.across(x).clamp(self.left, self.right);
        (at(from.min(to)), at(from.max(to)))
    }

    fn shade(&self, body: &mut String, part: &Part) {
        let (from, to) = self.part(part);
        let (y, w, h) = (self.top, to - from, self.bottom - self.top);
        let _ = writeln!(
            body,
            "<rect x=\"{from:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" {SHADE}/>"
        );
    }

    /// The edges of the part, over the lines of the grid.
    fn draw_ends(&self, body: &mut String, part: &Part) {
        let (from, to) = self.part(part);
        let (top, bottom) = (self.top, self.bottom);
        let edges = [
            (part.between.0.min(part.between.1), from),
            (part.between.0.max(part.between.1), to),
        ];
        // The ends of the axis are no ends of the part.
        let edges = edges
            .iter()
            .filter(|(end, _)| (-1e-6..=1.0 + 1e-6).contains(&self.x.along(*end)));
        let edges: String = edges
            .map(|(_, at)| format!("M{at:.2} {top:.2}V{bottom:.2}"))
            .collect();
        if !edges.is_empty() {
            let _ = writeln!(body, "<path d=\"{edges}\" {EDGE}/>");
        }
    }
}
