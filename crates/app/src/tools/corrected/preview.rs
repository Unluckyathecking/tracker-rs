//! The picture as it is measured, once it is corrected.

use crate::ui::theme::palette;
use eframe::egui::{
    Color32, Mesh, Pos2, Rect, Role, Sense, Shape, Stroke, TextureId, Ui, Vec2, WidgetInfo,
    epaint::Vertex, pos2, vec2,
};
use tracker_core::calibration::Mapping;
use tracker_core::geom::Point;

/// Pieces of the picture across and down. Each is flat, and so many hide that.
const CELLS: usize = 48;

pub struct Preview<'a> {
    /// The picture on show, and how much of the video it covers.
    pub picture: Option<(TextureId, Vec2)>,
    /// Width and height of the video.
    pub size: (f64, f64),
    pub mapping: &'a Mapping,
    /// What to show if it is in the picture: bottom left and top right, in real units.
    pub around: [Point; 2],
    /// Drawn on it, by places in the video.
    pub line: &'a [Point],
}

/// Part of the plane, cut into cells. For each corner, its place in the video.
struct Grid {
    from: Point,
    step: Point,
    pixels: Vec<Point>,
}

impl Grid {
    fn new(mapping: &Mapping, [from, to]: [Point; 2]) -> Self {
        let step = (to - from) * (1.0 / CELLS as f64);
        let place = |k: usize| {
            let (i, j) = (k % (CELLS + 1), k / (CELLS + 1));
            mapping.to_pixel(world(from, step, i, j))
        };
        let pixels = (0..(CELLS + 1).pow(2)).map(place).collect();
        Self { from, step, pixels }
    }

    /// The four corners of each cell that can be seen, anticlockwise from the bottom left.
    fn seen(&self, (w, h): (f64, f64)) -> Vec<[usize; 4]> {
        let across = CELLS + 1;
        let cells = (0..CELLS).flat_map(|j| (0..CELLS).map(move |i| j * across + i));
        let corners = cells.map(|k| [k, k + 1, k + 1 + across, k + across]);
        let inside = |p: Point| (0.0..=w).contains(&p.x) && (0.0..=h).contains(&p.y);
        let is_seen = |cell: &[usize; 4]| {
            let [a, b, _, d] = cell.map(|k| self.pixels[k]);
            // Behind the camera everything is the other way round.
            let turn = (b.x - a.x) * (d.y - a.y) - (b.y - a.y) * (d.x - a.x);
            turn < 0.0 && cell.iter().all(|k| inside(self.pixels[*k]))
        };
        corners.filter(is_seen).collect()
    }

    /// The part that these cells take up.
    fn around(&self, cells: &[[usize; 4]]) -> Option<[Point; 2]> {
        let mut ends = cells
            .iter()
            .flatten()
            .map(|k| world(self.from, self.step, k % (CELLS + 1), k / (CELLS + 1)));
        let first = ends.next()?;
        Some(ends.fold([first; 2], |[low, high], p| {
            [
                Point::new(low.x.min(p.x), low.y.min(p.y)),
                Point::new(high.x.max(p.x), high.y.max(p.y)),
            ]
        }))
    }
}

fn world(from: Point, step: Point, i: usize, j: usize) -> Point {
    Point::new(from.x + step.x * i as f64, from.y + step.y * j as f64)
}

impl Preview<'_> {
    /// As large as fits. Returns whether there was anything to show.
    pub fn show(&self, ui: &mut Ui) -> bool {
        let coarse = Grid::new(self.mapping, self.around);
        let Some(part) = coarse.around(&coarse.seen(self.size)) else {
            return false;
        };
        let grid = Grid::new(self.mapping, part);
        let real = part[1] - part[0];
        let room = vec2(ui.available_width(), 260.0);
        let scale = (f64::from(room.x) / real.x).min(f64::from(room.y) / real.y);
        let size = vec2((real.x * scale) as f32, (real.y * scale) as f32);
        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(Role::Image, true, "The corrected picture"));
        let place = |p: Point| {
            let p = (p - part[0]) * scale;
            pos2(rect.left() + p.x as f32, rect.bottom() - p.y as f32)
        };
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(rect, 0.0, Color32::BLACK);
        if let Some((texture, covers)) = self.picture {
            painter.add(Shape::mesh(grid.mesh(self.size, texture, covers, rect)));
        }
        let line: Vec<Pos2> = self
            .line
            .iter()
            .map(|p| place(self.mapping.to_world(*p)))
            .collect();
        painter.line(line, Stroke::new(2.0, palette(ui).now));
        true
    }
}

impl Grid {
    fn mesh(&self, size: (f64, f64), texture: TextureId, covers: Vec2, rect: Rect) -> Mesh {
        let mut mesh = Mesh::with_texture(texture);
        let vertex = |(k, p): (usize, &Point)| {
            let part = |k: usize| k as f32 / CELLS as f32;
            let (i, j) = (part(k % (CELLS + 1)), part(k / (CELLS + 1)));
            Vertex {
                pos: rect.left_bottom() + vec2(i * rect.width(), -j * rect.height()),
                uv: pos2(p.x as f32 / covers.x, p.y as f32 / covers.y),
                color: Color32::WHITE,
            }
        };
        mesh.vertices = self.pixels.iter().enumerate().map(vertex).collect();
        for cell in self.seen(size) {
            let [a, b, c, d] = cell.map(|k| k as u32);
            mesh.add_triangle(a, b, c);
            mesh.add_triangle(a, c, d);
        }
        mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Unit;
    use crate::model::testing::session;

    const SIZE: (f64, f64) = (640.0, 480.0);

    /// The floor of a room, with its horizon at a quarter of the height.
    fn floor(x: f64, far: f64) -> Point {
        Point::new(320.0 + 300.0 * x / far, 120.0 + 400.0 / far)
    }

    #[test]
    fn every_piece_comes_from_where_it_is_in_the_video() {
        let corners = [(-1.0, 2.0), (1.0, 2.0), (1.0, 4.0), (-1.0, 4.0)];
        let found =
            session().straightened(corners.map(|(x, y)| floor(x, y)), (2.0, 2.0), Unit::Metres);
        let mapping = found.unwrap().mapping;
        // Far behind the camera and out of the picture too.
        let grid = Grid::new(&mapping, [Point::new(-6.0, -6.0), Point::new(8.0, 8.0)]);
        let seen = grid.seen(SIZE);
        assert!(!seen.is_empty() && seen.len() < CELLS * CELLS);
        for cell in &seen {
            for k in cell {
                let (i, j) = (k % (CELLS + 1), k / (CELLS + 1));
                let real = world(grid.from, grid.step, i, j);
                // It is measured from the corner that is 1 m to the left and 2 m away.
                let far = real.y + 2.0;
                assert!(far > 0.0);
                let at = floor(real.x - 1.0, far);
                assert!(grid.pixels[*k].distance(at) < 1e-6, "{real:?}");
            }
        }
        let [low, high] = grid.around(&seen).unwrap();
        assert!(low.y > -2.0 && high.y <= 8.0);
    }

    #[test]
    fn nothing_in_view_shows_nothing() {
        let grid = Grid::new(
            &session().project().mapping().unwrap(),
            [Point::new(1e6, 1e6), Point::new(2e6, 2e6)],
        );
        assert!(grid.around(&grid.seen(SIZE)).is_none());
    }
}
