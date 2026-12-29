//! Temperature history: fixed 0 to 100 °C axis, four grid lines, and one dash
//! style per sensor so the series do not rely on colour.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, Hsla, PathBuilder, Pixels, Window, canvas, div, point, px};

use super::data::{HISTORY_SAMPLES, History, Slot};
use crate::components::explain::explain;
use crate::components::explanations::overview as texts;
use crate::theme::{self, size::*};

const LINE_WIDTH: Pixels = SPACE_1;
const STROKE: Pixels = px(1.5);
const GRID_STROKE: Pixels = px(1.);
const GRID_LINES: usize = 4;
const LEGEND_SWATCH: Pixels = px(24.);
const AXIS_WIDTH: Pixels = px(40.);
/// Top to bottom; the first four have a grid line.
const AXIS_LABELS: [&str; 5] = ["100 °C", "75", "50", "25", "0"];

/// Samples, colour and dash style of one series.
type Line = (Vec<Option<f32>>, Hsla, &'static [Pixels]);

/// Dash and gap lengths of each place; solid, dashed, dotted.
fn dashes(slot: usize) -> &'static [Pixels] {
    const DASHED: [Pixels; 2] = [px(8.), px(4.)];
    const DOTTED: [Pixels; 2] = [px(2.), px(3.)];
    match slot {
        0 => &[],
        1 => &DASHED,
        _ => &DOTTED,
    }
}

/// The series colour of each place, shared with its tile.
pub fn slot_color(slot: usize, cx: &App) -> Hsla {
    let tokens = theme::tokens(cx);
    match slot {
        0 => tokens.series_cpu,
        1 => tokens.series_gpu,
        _ => tokens.series_board,
    }
}

fn summary(slot: &Slot) -> String {
    let latest = slot.series.samples().last().flatten();
    match (latest, slot.series.session_max) {
        (Some(now), Some(max)) => {
            format!("{} {now:.0} °C, maximum {max:.0} °C", slot.label())
        }
        _ => format!("{} --", slot.label()),
    }
}

/// One line sample and summary per sensor, in tile order. Each keeps the colour
/// and dash of its place.
fn legend(text: Vec<(usize, String)>, cx: &App) -> impl Iterator<Item = gpui_kit::Div> {
    text.into_iter().map(|(slot, text)| {
        let (color, dash) = (slot_color(slot, cx), dashes(slot));
        div()
            .flex()
            .items_center()
            .gap(SPACE_2)
            .child(line_sample(color, dash))
            .child(text)
    })
}

/// `height` is the height of the plot below the legend.
/// It is one tab stop, and its explanation ends with the summary of the values.
pub fn history_chart(history: &History, height: Pixels, cx: &App) -> impl IntoElement + use<> {
    // A place that never had a reading has no line and no legend.
    let read = || {
        let places = history.slots.iter().enumerate();
        places.filter(|(_, slot)| slot.has_reading())
    };
    let text: Vec<(usize, String)> = read().map(|(index, slot)| (index, summary(slot))).collect();
    let spoken: Vec<&str> = text.iter().map(|(_, text)| text.as_str()).collect();
    let spoken = spoken.join("; ");
    let series: Vec<Line> = read()
        .map(|(index, slot)| {
            let samples = slot.series.samples().collect();
            (samples, slot_color(index, cx), dashes(index))
        })
        .collect();
    let enough = series
        .iter()
        .any(|(samples, ..)| samples.iter().flatten().count() >= 2);
    let grid = cx.theme().border;
    let plot = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            paint_grid(grid, bounds, window);
            for (samples, color, dash) in &series {
                paint_series(samples, *color, dash, bounds, window);
            }
        },
    )
    .size_full();

    let chart =
        div()
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(SPACE_4)
                    .text_size(TYPE_LABEL)
                    .text_color(cx.theme().muted_foreground)
                    .children(legend(text, cx)),
            )
            .child(div().h(height).flex().gap(SPACE_2).child(axis(cx)).child(
                div().flex_1().child(if enough {
                    plot.into_any_element()
                } else {
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child("Collecting data")
                        .into_any_element()
                }),
            ));
    explain(
        "explain-history",
        "Temperature history",
        texts::TEMPERATURE_HISTORY,
        chart,
    )
    .tab_stop()
    .then(spoken)
}

fn axis(cx: &App) -> impl IntoElement {
    div()
        .w(AXIS_WIDTH)
        .flex()
        .flex_col()
        .justify_between()
        .text_size(TYPE_LABEL)
        .text_color(theme::tokens(cx).text_faint)
        .children(AXIS_LABELS.map(|label| div().child(label)))
}

fn line_sample(color: Hsla, dash: &'static [Pixels]) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let middle = bounds.origin.y + bounds.size.height / 2.;
            let ends = [bounds.left(), bounds.right()];
            let mut path = PathBuilder::stroke(STROKE);
            if !dash.is_empty() {
                path = path.dash_array(dash);
            }
            path.move_to(point(ends[0], middle));
            path.line_to(point(ends[1], middle));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .w(LEGEND_SWATCH)
    .h(LINE_WIDTH)
}

fn paint_grid(color: Hsla, bounds: Bounds<Pixels>, window: &mut Window) {
    for line in 0..GRID_LINES {
        let y = bounds.origin.y + bounds.size.height * (line as f32 / GRID_LINES as f32);
        let mut path = PathBuilder::stroke(GRID_STROKE);
        path.move_to(point(bounds.left(), y));
        path.line_to(point(bounds.right(), y));
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }
}

fn paint_series(
    samples: &[Option<f32>],
    color: Hsla,
    dash: &[Pixels],
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let mut path = PathBuilder::stroke(STROKE);
    if !dash.is_empty() {
        path = path.dash_array(dash);
    }
    let mut drawing = false;
    for position in positions(samples) {
        match position {
            Some((x, y)) => {
                let target = point(
                    bounds.origin.x + bounds.size.width * x,
                    bounds.origin.y + bounds.size.height * y,
                );
                if drawing {
                    path.line_to(target);
                } else {
                    path.move_to(target);
                }
                drawing = true;
            }
            None => drawing = false,
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Fractions of the plot, newest sample at the right edge. `None` is a gap.
fn positions(samples: &[Option<f32>]) -> impl Iterator<Item = Option<(f32, f32)>> + '_ {
    let offset = HISTORY_SAMPLES.saturating_sub(samples.len());
    let step = 1. / (HISTORY_SAMPLES - 1) as f32;
    samples.iter().enumerate().map(move |(index, sample)| {
        sample.map(|value| {
            (
                (offset + index) as f32 * step,
                1. - value.clamp(0., 100.) / 100.,
            )
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_sample_is_at_the_right_edge_and_gaps_stay_gaps() {
        let points: Vec<_> = positions(&[Some(50.), None, Some(150.)]).collect();
        assert_eq!(points[1], None);
        assert!(points[2].is_some_and(|(x, y)| (x - 1.).abs() < 1e-5 && y == 0.));
    }
}
