//! Temperature history: fixed 0 to 100 °C axis, four grid lines, and one dash
//! style per sensor so the series do not rely on colour.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, Hsla, PathBuilder, Pixels, Role, Window, canvas, div, point, px};

use super::data::{HISTORY_SAMPLES, History, Sensor, Series};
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

/// Dash and gap lengths; solid, dashed, dotted.
fn dashes(sensor: Sensor) -> &'static [Pixels] {
    const DASHED: [Pixels; 2] = [px(8.), px(4.)];
    const DOTTED: [Pixels; 2] = [px(2.), px(3.)];
    match sensor {
        Sensor::Cpu => &[],
        Sensor::Gpu => &DASHED,
        Sensor::Board => &DOTTED,
    }
}

fn color(sensor: Sensor, cx: &App) -> Hsla {
    let tokens = theme::tokens(cx);
    match sensor {
        Sensor::Cpu => tokens.series_cpu,
        Sensor::Gpu => tokens.series_gpu,
        Sensor::Board => tokens.series_board,
    }
}

fn summary(sensor: Sensor, series: &Series) -> String {
    let latest = series.samples().last().flatten();
    match (latest, series.session_max) {
        (Some(now), Some(max)) => {
            format!("{} {now:.0} °C, maximum {max:.0} °C", sensor.name())
        }
        _ => format!("{} --", sensor.name()),
    }
}

/// One line sample and summary per sensor, in `Sensor::ALL` order.
fn legend(text: Vec<String>, cx: &App) -> impl Iterator<Item = gpui_kit::Div> {
    let lines = Sensor::ALL.map(|sensor| (color(sensor, cx), dashes(sensor)));
    lines.into_iter().zip(text).map(|((color, dash), text)| {
        div()
            .flex()
            .items_center()
            .gap(SPACE_2)
            .child(line_sample(color, dash))
            .child(text)
    })
}

/// `height` is the height of the plot below the legend.
/// It is one tab stop, and shows its summary on keyboard focus as on hover.
pub fn history_chart(
    history: &History,
    height: Pixels,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let focus = window
        .use_keyed_state("history-focus", cx, |_, cx| {
            cx.focus_handle().tab_stop(true)
        })
        .read(cx)
        .clone();
    let focused = focus.is_focused(window);
    let text: Vec<String> = Sensor::ALL
        .iter()
        .map(|&sensor| summary(sensor, history.temperature(sensor)))
        .collect();
    let spoken = text.join("; ");
    let series: Vec<Line> = Sensor::ALL
        .into_iter()
        .map(|sensor| {
            let samples = history.temperature(sensor).samples().collect();
            (samples, color(sensor, cx), dashes(sensor))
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

    div()
        .id("temperature-history")
        .track_focus(&focus)
        .relative()
        .border(FOCUS_RING)
        .border_color(if focused {
            cx.theme().ring
        } else {
            cx.theme().transparent
        })
        .rounded(cx.theme().radius)
        .role(Role::Image)
        .aria_label(spoken.clone())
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
        .child(
            div()
                .h(height)
                .flex()
                .gap(SPACE_2)
                .child(axis(cx))
                .child(div().flex_1().child(if enough {
                    plot.into_any_element()
                } else {
                    div()
                        .text_color(cx.theme().muted_foreground)
                        .child("Collecting data")
                        .into_any_element()
                })),
        )
        .when(focused, |chart| chart.child(focus_hint(spoken.clone(), cx)))
        .tooltip(move |window, cx| Tooltip::new(spoken.clone()).build(window, cx))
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

/// The tooltip text, placed over the chart for keyboard users.
fn focus_hint(text: String, cx: &App) -> impl IntoElement {
    div()
        .absolute()
        .top(SPACE_6)
        .left(AXIS_WIDTH + SPACE_4)
        .px(SPACE_2)
        .py(SPACE_1)
        .rounded(cx.theme().radius)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().popover)
        .text_size(TYPE_LABEL)
        .child(text)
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
