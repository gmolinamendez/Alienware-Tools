//! What the plot draws, and the drawing itself.

use alien_core::CurvePoint;
use gpui_kit::{Bounds, Hsla, PathBuilder, Pixels, Point, Window, fill, point, px, size};

use super::geometry;

const HANDLE: Pixels = px(8.);
const SELECTED_HANDLE: Pixels = px(12.);
const SELECTED_RING: Pixels = px(2.);
const SELECTED_LINE: Pixels = px(2.);
const OTHER_LINE: Pixels = px(1.);
const GRID_LINE: Pixels = px(1.);
const DASH: Pixels = px(4.);
const DOT: Pixels = px(2.);
const MARKER_REACH: Pixels = px(7.);
const MARKER_LINE: Pixels = px(1.5);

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
    /// The boost the fan has now, drawn as a dotted line.
    pub applied: Option<u8>,
    pub lines: Vec<Line>,
    pub markers: Vec<Marker>,
    pub selected_point: usize,
    pub grid: Hsla,
    pub ring: Hsla,
}

pub fn paint(scene: &Scene, bounds: Bounds<Pixels>, window: &mut Window) {
    paint_grid(scene, bounds, window);
    if let Some(boost) = scene.applied {
        let ends = [CurvePoint::new(0, boost), CurvePoint::new(100, boost)];
        stroke(&ends, bounds, GRID_LINE, Some(DOT), scene.ring, window);
    }
    for line in &scene.lines {
        let (width, dash) = if line.selected {
            (SELECTED_LINE, None)
        } else {
            (OTHER_LINE, Some(DASH))
        };
        stroke(&line.points, bounds, width, dash, line.color, window);
    }
    for line in scene.lines.iter().filter(|line| line.selected) {
        paint_handles(line, scene, bounds, window);
    }
    for marker in &scene.markers {
        diamond(place(marker.at, bounds), marker, window);
    }
}

fn place(value: CurvePoint, bounds: Bounds<Pixels>) -> Point<Pixels> {
    let (across, down) = geometry::position(value);
    point(
        bounds.origin.x + bounds.size.width * across,
        bounds.origin.y + bounds.size.height * down,
    )
}

fn paint_grid(scene: &Scene, bounds: Bounds<Pixels>, window: &mut Window) {
    for step in (10..100).step_by(10) {
        let top = place(CurvePoint::new(step, 100), bounds);
        let left = place(CurvePoint::new(0, step), bounds);
        let vertical = Bounds::new(top, size(GRID_LINE, bounds.size.height));
        let horizontal = Bounds::new(left, size(bounds.size.width, GRID_LINE));
        window.paint_quad(fill(vertical, scene.grid));
        window.paint_quad(fill(horizontal, scene.grid));
    }
}

fn stroke(
    points: &[CurvePoint],
    bounds: Bounds<Pixels>,
    width: Pixels,
    dash: Option<Pixels>,
    color: Hsla,
    window: &mut Window,
) {
    let mut path = PathBuilder::stroke(width);
    if let Some(dash) = dash {
        path = path.dash_array(&[dash, dash]);
    }
    for (index, &value) in points.iter().enumerate() {
        if index == 0 {
            path.move_to(place(value, bounds));
        } else {
            path.line_to(place(value, bounds));
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn paint_handles(line: &Line, scene: &Scene, bounds: Bounds<Pixels>, window: &mut Window) {
    for (index, &value) in line.points.iter().enumerate() {
        let selected = index == scene.selected_point;
        let width = if selected { SELECTED_HANDLE } else { HANDLE };
        if selected {
            let ring = width + SELECTED_RING + SELECTED_RING;
            square(place(value, bounds), ring, scene.ring, window);
        }
        square(place(value, bounds), width, line.color, window);
    }
}

fn square(center: Point<Pixels>, width: Pixels, color: Hsla, window: &mut Window) {
    let origin = point(center.x - width / 2., center.y - width / 2.);
    window
        .paint_quad(fill(Bounds::new(origin, size(width, width)), color).corner_radii(width / 2.));
}

fn diamond(center: Point<Pixels>, marker: &Marker, window: &mut Window) {
    let reach = MARKER_REACH;
    let mut path = if marker.winning {
        PathBuilder::fill()
    } else {
        PathBuilder::stroke(MARKER_LINE)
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
