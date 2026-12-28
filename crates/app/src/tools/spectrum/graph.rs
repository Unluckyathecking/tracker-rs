//! The small graph: brightness against wavelength, or against distance until there is a scale.

use super::read::{Scaled, Seen, Which};
use crate::ui::theme::palette;
use crate::ui::{Along, at_limits, small_graph, small_graph_height};
use eframe::egui::Ui;
use egui_plot::{Line, MarkerShape, PlotPoints, Points, VLine};
use tracker_core::geom::Measured;
use tracker_core::light::{Channel, SpectrumPoint};

/// What to draw, with wavelengths or distances along the bottom.
struct Drawing {
    axis: (&'static str, Along),
    points: Vec<[f64; 2]>,
    /// The same beyond the known lines, where the scale is a guess, on either side.
    beyond: [Vec<[f64; 2]>; 2],
    /// As bright as the camera can show.
    clipped: Vec<[f64; 2]>,
}

fn against_distance(seen: &Seen, colour: Channel) -> Drawing {
    let all = || seen.profile.points.iter();
    let clipped = all().filter(|p| p.clipped > 0.0);
    Drawing {
        axis: ("Distance", Along::new("pixels", 0.0)),
        points: all().map(|p| [p.distance, p.light.of(colour)]).collect(),
        beyond: Default::default(),
        clipped: clipped.map(|p| [p.distance, p.light.of(colour)]).collect(),
    }
}

fn against_wavelength(scaled: &Scaled, colour: Channel) -> Drawing {
    let at = |p: &SpectrumPoint| [p.wavelength.value.value, p.light.of(colour)];
    let all = &scaled.spectrum.points;
    let is_known = |p: &SpectrumPoint| !p.wavelength.beyond_marks;
    let first = all.iter().position(is_known).unwrap_or(0);
    let last = all.iter().rposition(is_known).unwrap_or(first);
    let clipped = all.iter().filter(|p| p.clipped > 0.0);
    // One point more on either side, so that no gap is seen.
    let part = |from: usize, to: usize| all[from..to.min(all.len())].iter().map(at).collect();
    Drawing {
        axis: ("Wavelength", Along::new("nm", 0.0)),
        points: part(first, last + 1),
        beyond: [part(0, first + 1), part(last.min(all.len()), all.len())],
        clipped: clipped.map(at).collect(),
    }
}

pub fn show(ui: &mut Ui, seen: &Seen, which: &Which) {
    let colour = which.part.colour;
    let scaled = seen.scaled();
    let drawing = match scaled {
        Some(scaled) => against_wavelength(scaled, colour),
        None => against_distance(seen, colour),
    };
    let across = |place: f64| match scaled {
        Some(scaled) => Some(scaled.at(Measured::new(place, 0.0))?.value.value),
        None => Some(place),
    };
    let tops = seen.peaks.iter().filter_map(|peak| {
        let place = peak.distance.value;
        Some([across(place)?, seen.profile.light_at(place)?.of(colour)])
    });
    let tops: Vec<[f64; 2]> = tops.collect();
    let line = which.part.line;
    let known = which.part.known.iter();
    let known = known.filter_map(|known| across(known.spot.place(&line?)?.value));
    let known: Vec<f64> = known.collect();
    let p = palette(ui);
    let height = small_graph_height(ui);
    let names = (drawing.axis, colour.quantity());
    let shown = small_graph(ui, "spectrum", height, names, |plot| {
        for known in known {
            plot.vline(VLine::new("", known).color(p.fit).width(1.0));
        }
        for part in drawing.beyond {
            let line = Line::new("", PlotPoints::from(part));
            plot.line(line.color(p.weak).width(1.2));
        }
        let line = Line::new("", PlotPoints::from(drawing.points));
        plot.line(line.color(p.data).width(1.8));
        at_limits(plot, drawing.clipped, p.on_alert);
        plot.points(Points::new("", tops.clone()).radius(5.0).color(p.ink));
        let inner = Points::new("", tops).shape(MarkerShape::Circle);
        plot.points(inner.radius(3.0).color(p.now));
    });
    let name = format!("Small graph of brightness against {}", drawing_name(scaled));
    shown.response.accessible_name(name);
}

fn drawing_name(scaled: Option<&Scaled>) -> &'static str {
    match scaled {
        Some(_) => "wavelength",
        None => "distance",
    }
}
