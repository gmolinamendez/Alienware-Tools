//! What the plot draws, and the drawing itself.

use alien_core::CurvePoint;
use gpui_kit::{Bounds, Hsla, PathBuilder, Pixels, Point, Window, fill, point, px, size};

use super::geometry;

const HANDLE: Pixels = px(8.);
const SELECTED_HANDLE: Pixels = px(12.);

/// One line to draw.
pub struct Line {
    pub points: Vec<CurvePoint>,
    pub color: Hsla,
    pub selected: bool,
}

/// Where a sensor's current temperature sits on its curve.
pub struct Marker {
    pub at: CurvePoint,
    pub color: Hsla,
    pub winning: bool,
}

pub struct Scene {
    pub lines: Vec<Line>,
    pub markers: Vec<Marker>,
    pub selected_point: usize,
    pub grid: Hsla,
    pub ring: Hsla,
}

pub fn paint(scene: &Scene, bounds: Bounds<Pixels>, window: &mut Window) {
    let at = |value: CurvePoint| {
        let (across, down) = geometry::position(value);
        point(
            bounds.origin.x + bounds.size.width * across,
            bounds.origin.y + bounds.size.height * down,
        )
    };
    for step in (10..100).step_by(10) {
        let vertical = CurvePoint::new(step, 100);
        let horizontal = CurvePoint::new(0, step);
        let top = Bounds::new(at(vertical), size(px(1.), bounds.size.height));
        let left = Bounds::new(at(horizontal), size(bounds.size.width, px(1.)));
        window.paint_quad(fill(top, scene.grid));
        window.paint_quad(fill(left, scene.grid));
    }
    for line in &scene.lines {
        let mut path = PathBuilder::stroke(if line.selected { px(2.) } else { px(1.) });
        if !line.selected {
            path = path.dash_array(&[px(4.), px(4.)]);
        }
        for (index, &value) in line.points.iter().enumerate() {
            if index == 0 {
                path.move_to(at(value));
            } else {
                path.line_to(at(value));
            }
        }
        if let Ok(path) = path.build() {
            window.paint_path(path, line.color);
        }
    }
    for line in scene.lines.iter().filter(|line| line.selected) {
        for (index, &value) in line.points.iter().enumerate() {
            let selected = index == scene.selected_point;
            let width = if selected { SELECTED_HANDLE } else { HANDLE };
            if selected {
                square(at(value), width + px(4.), scene.ring, window);
            }
            square(at(value), width, line.color, window);
        }
    }
    for marker in &scene.markers {
        diamond(at(marker.at), marker, window);
    }
}

fn square(center: Point<Pixels>, width: Pixels, color: Hsla, window: &mut Window) {
    let origin = point(center.x - width / 2., center.y - width / 2.);
    window
        .paint_quad(fill(Bounds::new(origin, size(width, width)), color).corner_radii(width / 2.));
}

fn diamond(center: Point<Pixels>, marker: &Marker, window: &mut Window) {
    let reach = px(7.);
    let mut path = if marker.winning {
        PathBuilder::fill()
    } else {
        PathBuilder::stroke(px(1.5))
    };
    path.move_to(point(center.x, center.y - reach));
    path.line_to(point(center.x + reach, center.y));
    path.line_to(point(center.x, center.y + reach));
    path.line_to(point(center.x - reach, center.y));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, marker.color);
    }
}
