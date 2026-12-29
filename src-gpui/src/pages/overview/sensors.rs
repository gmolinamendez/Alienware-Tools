//! Every sensor of the computer, in a section that is closed at first.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Role, SharedString, Window, div};

use super::Page;
use crate::components::explain::explain;
use crate::components::explanations::overview as texts;
use crate::components::section::{section_frame, section_header};
use crate::pages::sensors::{SensorRow, hottest, hottest_first};
use crate::theme::size::*;

/// Columns of the open list.
const fn columns(window_width: f32) -> u16 {
    if window_width >= 1920. {
        4
    } else if window_width >= 1280. {
        3
    } else {
        2
    }
}

impl Page {
    /// `None` until a reading has named the sensors.
    pub(super) fn sensor_section(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let Some(Ok(read)) = self.thermal() else {
            return None;
        };
        let sensors = &read.snapshot.temperatures;
        if sensors.is_empty() {
            return None;
        }
        let mut label = format!("Sensors: {}, {}", sensors.len(), hottest(sensors));
        if let Some(age) = &self.age {
            label = format!("{label}, last update {age} ago");
        }
        let list = self.sensors_open.then(|| {
            let cells = hottest_first(sensors)
                .into_iter()
                .enumerate()
                .map(|(place, row)| cell(place, row, cx));
            div()
                .id("sensor-list")
                .role(Role::List)
                .aria_label("Sensors, hottest first")
                .grid()
                .grid_cols(columns(window.viewport_size().width.into()))
                .gap_x(SPACE_6)
                .gap_y(SPACE_1)
                .px(SPACE_3)
                .pb(SPACE_2)
                .children(cells.collect::<Vec<_>>())
                .debug_selector(|| "sensor-list".into())
        });
        let label = SharedString::from(label);
        let header = section_header("sensors", label.clone(), self.sensors_open).on_click(
            cx.listener(|page, _, _, cx| {
                page.sensors_open = !page.sensors_open;
                cx.notify();
            }),
        );
        let frame = section_frame(cx)
            .child(explain(
                ("sensors", 0usize),
                label,
                texts::SENSOR_LIST,
                header,
            ))
            .children(list);
        let section = self
            .reveal
            .block("reveal-sensors", window, cx)
            .debug_selector(|| "sensor-section".into())
            .child(frame);
        Some(section)
    }
}

/// Name on the left, temperature on the right, so that columns line up.
fn cell(place: usize, row: SensorRow, cx: &mut Context<Page>) -> impl IntoElement + use<> {
    let value: SharedString = match row.degrees {
        Some(degrees) => format!("{degrees:.0} °C").into(),
        None => "No reading".into(),
    };
    let muted = cx.theme().muted_foreground;
    div()
        .id(("sensor", place))
        .role(Role::ListItem)
        .aria_label(format!("{}, {value}", row.label))
        .flex()
        .gap(SPACE_3)
        .min_w_0()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(muted)
                .child(row.label),
        )
        .child(
            div()
                .when(row.degrees.is_none(), |value| value.text_color(muted))
                .child(value),
        )
}
