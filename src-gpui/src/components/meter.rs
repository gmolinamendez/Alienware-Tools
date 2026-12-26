use gpui_kit::assets::IconName;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, SharedString, div};

use crate::theme::size::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Normal,
    Warm,
    Hot,
}

impl Level {
    /// Thresholds in degrees Celsius.
    pub fn for_temperature(celsius: i32) -> Self {
        match celsius {
            95.. => Self::Hot,
            80.. => Self::Warm,
            _ => Self::Normal,
        }
    }
}

/// Horizontal gauge. `percent` is `None` when the value is unknown.
pub fn meter(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value_text: impl Into<SharedString>,
    percent: Option<f32>,
    level: Level,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    // Warnings carry an icon and a word, never colour alone.
    let (color, warning) = match level {
        Level::Normal => (theme.progress_bar, None),
        Level::Warm => (theme.warning, Some("Warm")),
        Level::Hot => (theme.danger, Some("Hot")),
    };
    let label: SharedString = label.into();
    let value_text: SharedString = percent.map_or_else(|| "--".into(), |_| value_text.into());
    div()
        .flex()
        .flex_col()
        .gap(SPACE_1)
        .child(
            div()
                .flex()
                .items_center()
                .gap(SPACE_2)
                .child(div().flex_1().child(label.clone()))
                .when_some(warning, |row, word| {
                    row.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(SPACE_1)
                            .text_color(color)
                            .child(Icon::new(IconName::TriangleAlert).size(SPACE_3))
                            .child(word),
                    )
                })
                .child(value_text),
        )
        .child(
            Progress::new(id)
                .h(METER_HEIGHT)
                .color(color)
                .value(percent.unwrap_or(0.))
                .accessibility_label(label),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperature_thresholds_are_inclusive() {
        assert_eq!(Level::for_temperature(79), Level::Normal);
        assert_eq!(Level::for_temperature(80), Level::Warm);
        assert_eq!(Level::for_temperature(94), Level::Warm);
        assert_eq!(Level::for_temperature(95), Level::Hot);
    }
}
