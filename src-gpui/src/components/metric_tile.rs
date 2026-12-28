use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, Bounds, Hsla, PathBuilder, Pixels, SharedString, Window, canvas, div, point};

use crate::components::meter::Level;
use crate::theme::{self, size::*};

/// Samples kept by a tile sparkline.
pub const SPARKLINE_SAMPLES: usize = 60;

pub struct Metric {
    pub label: SharedString,
    pub series: Hsla,
    /// `None` is shown as "--", never as zero.
    pub value: Option<SharedString>,
    pub unit: SharedString,
    pub detail: SharedString,
    /// Above normal the detail line gets a warning colour and icon. The words
    /// that say so are part of `detail`.
    pub level: Level,
    /// Oldest first, each 0 to 100.
    pub history: Vec<f32>,
}

pub fn metric_tile(metric: Metric, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let faint = theme::tokens(cx).text_faint;
    let Metric {
        label,
        series,
        value,
        unit,
        detail,
        level,
        history,
    } = metric;
    let warning = match level {
        Level::Normal => None,
        Level::Warm => Some(theme.warning),
        Level::Hot => Some(theme.danger),
    };
    let known = value.is_some();
    div()
        .flex()
        .flex_col()
        .gap(SPACE_1)
        .p(SPACE_3)
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.group_box)
        .child(
            div()
                .flex()
                .items_center()
                .gap(SPACE_2)
                .text_size(TYPE_LABEL)
                .text_color(theme.muted_foreground)
                .child(div().size(SPACE_2).rounded_full().bg(series))
                .child(div().min_w_0().truncate().child(label)),
        )
        .child(
            div()
                .flex()
                .items_end()
                .gap(SPACE_1)
                .child(
                    div()
                        .text_size(TYPE_DISPLAY)
                        .line_height(TYPE_DISPLAY_LINE)
                        .child(value.unwrap_or_else(|| "--".into())),
                )
                .when(known, |row| row.child(div().text_color(faint).child(unit)))
                // Beside the value, so that the tile stays low.
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .pl(SPACE_2)
                        .child(sparkline(history, series)),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(SPACE_1)
                .text_size(TYPE_LABEL)
                .text_color(warning.unwrap_or(theme.muted_foreground))
                .when(warning.is_some(), |line| {
                    line.child(Icon::new(IconName::TriangleAlert).size(SPACE_3))
                })
                .child(div().min_w_0().truncate().child(detail)),
        )
}

fn sparkline(history: Vec<f32>, color: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| paint_line(&history, color, bounds, window),
    )
    .w_full()
    .h(SPACE_6)
}

fn paint_line(history: &[f32], color: Hsla, bounds: Bounds<Pixels>, window: &mut Window) {
    let points = sparkline_points(history);
    if points.len() < 2 {
        return;
    }
    let mut path = PathBuilder::stroke(SPARKLINE_STROKE);
    for (index, (x, y)) in points.into_iter().enumerate() {
        let position = point(
            bounds.origin.x + bounds.size.width * x,
            bounds.origin.y + bounds.size.height * y,
        );
        if index == 0 {
            path.move_to(position);
        } else {
            path.line_to(position);
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

/// Positions as fractions of the drawing area. The newest sample is on the
/// right edge; a short history leaves the left side empty.
fn sparkline_points(history: &[f32]) -> Vec<(f32, f32)> {
    let recent = &history[history.len().saturating_sub(SPARKLINE_SAMPLES)..];
    let step = 1. / (SPARKLINE_SAMPLES - 1) as f32;
    let offset = SPARKLINE_SAMPLES - recent.len();
    recent
        .iter()
        .enumerate()
        .map(|(index, value)| {
            (
                (offset + index) as f32 * step,
                1. - value.clamp(0., 100.) / 100.,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_sample_is_at_the_right_edge_and_old_ones_drop_off() {
        let history: Vec<f32> = (0..100).map(|value| value as f32).collect();
        let points = sparkline_points(&history);
        assert_eq!(points.len(), SPARKLINE_SAMPLES);
        assert_eq!(points.first().map(|point| point.0), Some(0.));
        assert!(
            points
                .last()
                .is_some_and(|point| (point.0 - 1.).abs() < 1e-5)
        );
        assert!(sparkline_points(&[150.]).iter().all(|point| point.1 == 0.));
    }
}
