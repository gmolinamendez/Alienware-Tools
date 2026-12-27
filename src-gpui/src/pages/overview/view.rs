//! Layout of the page, section 4.1 of the design.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Div, Pixels, SharedString, Window, div, px};

use super::Page;
use super::chart::{history_chart, slot_color};
use super::data::{Problem, SENSOR_SLOTS, Thermal, fan_summary, listed_modes};
use crate::components::banner::{BannerKind, banner};
use crate::components::button::secondary_button;
use crate::components::card::{CardState, card};
use crate::components::explain::explain;
use crate::components::explanations::overview as texts;
use crate::components::meter::Level;
use crate::components::metric_tile::{Metric, metric_tile};
use crate::components::power_mode::power_mode_picker;
use crate::service::{self, Request};
use crate::theme::{self, size::*};

/// Heights of the design at 1280x720 and, when wide, at 1920x1080.
struct Heights {
    tile: Pixels,
    plot: Pixels,
}

const NORMAL: Heights = Heights {
    tile: px(104.),
    plot: px(173.),
};
const WIDE: Heights = Heights {
    tile: px(176.),
    plot: px(399.),
};

const NEEDS_ADMINISTRATOR: &str = "Fan data needs administrator";
const NO_FANS: &str = "No supported fan hardware";
const MONITORING_OFF: &str = "Monitoring is off. Turn it on in Settings.";

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let wide = window.viewport_size().width >= WIDE_WINDOW;
        let (heights, padding, gap) = if wide {
            (&WIDE, SPACE_5, SPACE_4)
        } else {
            (&NORMAL, SPACE_4, SPACE_3)
        };
        let banner = self.problem_banner(cx);
        // A banner takes its height from the history plot.
        let plot = if banner.is_some() {
            heights.plot - BANNER_HEIGHT
        } else {
            heights.plot
        };
        let tiles = self.tiles(heights.tile, gap, cx);
        let tiles = self.reveal.block("reveal-tiles", window, cx).child(tiles);
        let content = div()
            .id("overview")
            .track_scroll(&self.reveal.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(padding)
            .flex()
            .flex_col()
            .gap(gap)
            .child(tiles)
            .child(self.power_modes(cx))
            .child(self.middle_rows(plot, gap, window, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .children(banner)
            .child(content)
    }
}

/// The thresholds of the design, in words so that colour is not the only sign.
fn word(level: Level) -> &'static str {
    match level {
        Level::Normal => "Normal",
        Level::Warm => "Warm",
        Level::Hot => "Hot",
    }
}

/// "CPU Internal Thermistor" is "CPU" on a tile. Other names are shown as the
/// machine gives them, cut off if they do not fit.
fn short_name(name: &str) -> &str {
    name.strip_suffix(" Internal Thermistor").unwrap_or(name)
}

/// What a screen reader says for a temperature tile: "CPU, 54 °C. Normal".
fn spoken(metric: &Metric) -> SharedString {
    match &metric.value {
        Some(value) => format!("{}, {value} °C. {}", metric.label, metric.detail).into(),
        None => format!("{}, no reading", metric.label).into(),
    }
}

/// A box of at least `height` whose card fills it.
fn filled(height: Pixels) -> Div {
    div().grid().grid_cols(1).min_w_0().min_h(height)
}

impl Page {
    /// History and lighting on the left, cooling on the right at their height.
    fn middle_rows(
        &self,
        plot: Pixels,
        gap: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let history = self.history_card(plot, cx);
        let history = self
            .reveal
            .block("reveal-history", window, cx)
            .child(history);
        let summary = self.lighting_card(cx);
        let summary = self
            .reveal
            .block("reveal-lighting", window, cx)
            .grid()
            .grid_cols(1)
            .child(summary);
        let cooling = self.cooling_card(cx);
        let cooling = self
            .reveal
            .block("reveal-cooling", window, cx)
            .grid()
            .grid_cols(1)
            .flex_1()
            .min_w_0()
            .child(cooling);
        let left = div()
            .flex_grow(2.)
            .flex_basis(px(0.))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(gap)
            .child(history)
            .child(summary);
        div().flex().gap(gap).child(left).child(cooling)
    }

    pub(super) fn thermal(&self) -> Option<Result<&Thermal, Problem>> {
        Some(self.thermal.as_ref()?.as_ref().map_err(|&problem| problem))
    }

    /// The page's own banner: why the values shown are old or missing. One
    /// banner at a time, and the service's wins.
    fn problem_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if service::has_banner(cx) {
            return None;
        }
        if !self.monitoring {
            // Nothing is read, so there is nothing to retry.
            self.thermal.as_ref()?;
            let kind = BannerKind::Info;
            return Some(banner(kind, MONITORING_OFF, None, cx).into_any_element());
        }
        let message = match self.problem? {
            Problem::Unavailable => "Hardware tool not found",
            Problem::NotAdministrator => NEEDS_ADMINISTRATOR,
            // Before the first reading the cards say this themselves.
            _ if matches!(self.thermal, Some(Ok(_))) => "Fan data could not be read",
            _ => return None,
        };
        let again = || Request::Refresh;
        let retry = self.retry_button("retry-reading", "Retry", texts::RETRY, again, cx);
        Some(banner(BannerKind::Error, message, Some(retry), cx).into_any_element())
    }

    /// Why a card that needs fan data has none. `None` when it has data.
    pub(super) fn missing_thermal(
        &self,
        retry_id: &'static str,
        cx: &mut Context<Self>,
    ) -> Option<CardState> {
        Some(match self.thermal() {
            None if !self.monitoring => CardState::Empty(MONITORING_OFF.into()),
            None => CardState::Loading,
            Some(Ok(_)) => return None,
            Some(Err(Problem::NoDevice)) => CardState::Empty(NO_FANS.into()),
            Some(Err(Problem::NotAdministrator)) => CardState::Empty(NEEDS_ADMINISTRATOR.into()),
            Some(Err(_)) if !self.monitoring => CardState::Empty(MONITORING_OFF.into()),
            Some(Err(_)) => CardState::Error {
                message: "Fan data could not be read".into(),
                retry: self.retry_button(retry_id, "Retry", texts::RETRY, || Request::Refresh, cx),
            },
        })
    }

    /// Content of the last reading, marked with its age if that is old.
    pub(super) fn aged(&self, content: AnyElement) -> CardState {
        match &self.age {
            Some(age) => CardState::Stale {
                content,
                age: age.clone().into(),
            },
            None => CardState::Ready(content),
        }
    }

    pub(super) fn retry_button(
        &self,
        id: &'static str,
        label: &'static str,
        explanation: &'static str,
        request: fn() -> Request,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let button =
            secondary_button(id, label, cx).on_click(move |_, _, cx| service::send(request(), cx));
        explain((id, 0usize), label, explanation, button).into_any_element()
    }

    fn tiles(&self, height: Pixels, gap: Pixels, cx: &App) -> impl IntoElement + use<> {
        let row = div().flex().gap(gap);
        if self.thermal.is_none() && self.monitoring {
            return row.children(["Temperature", "Temperature", "Temperature", "Fans"].map(
                |title| {
                    filled(height)
                        .flex_1()
                        .child(card(title, CardState::Loading, cx))
                },
            ));
        }
        // A place that never had a reading gets no tile.
        let sensors = (0..SENSOR_SLOTS)
            .filter(|&slot| !self.history.slots[slot].series.known().is_empty())
            .map(|slot| {
                let name = self.history.slots[slot].name();
                let metric = self.temperature_metric(slot, cx);
                let spoken = spoken(&metric);
                let shortened = (metric.label.as_ref() != name).then(|| name.to_owned());
                (slot, metric, spoken, texts::temperature(name), shortened)
            });
        let fans = self.fan_metric(cx);
        let spoken_fans = fans.label.clone();
        let tiles = sensors.chain([(SENSOR_SLOTS, fans, spoken_fans, texts::FASTEST_FAN, None)]);
        row.children(tiles.map(|(index, metric, label, explanation, full_name)| {
            let tile = metric_tile(metric, cx);
            let explained = explain(("explain-tile", index), label, explanation, tile);
            // A shortened name is given in full with the explanation.
            let explained = match full_name {
                Some(name) => explained.then(name),
                None => explained,
            };
            filled(height).flex_1().child(explained.tab_stop())
        }))
    }

    fn temperature_metric(&self, slot: usize, cx: &App) -> Metric {
        let place = &self.history.slots[slot];
        let series = &place.series;
        // An old reading keeps its last values and says how old they are; the
        // gap is in the chart.
        let value = match self.age {
            Some(_) => series.known().last().copied(),
            None => series.samples().last().flatten(),
        };
        // An old value is not said to be fine now.
        let level = match (&self.age, value) {
            (None, Some(degrees)) => Level::for_temperature(degrees.round() as i32),
            _ => Level::Normal,
        };
        let detail = match (&self.age, value, series.session_max) {
            (Some(age), Some(_), _) => format!("Last update {age} ago"),
            (None, Some(_), Some(max)) => format!("{} · maximum {max:.0} °C", word(level)),
            _ => "No reading".to_owned(),
        };
        Metric {
            label: short_name(place.name()).to_owned().into(),
            series: slot_color(slot, cx),
            value: value.map(|degrees| format!("{degrees:.0}").into()),
            unit: "°C".into(),
            detail: detail.into(),
            level,
            history: series.known(),
        }
    }

    fn fan_metric(&self, cx: &App) -> Metric {
        let fans = match self.thermal() {
            Some(Ok(read)) => read.snapshot.fans.as_slice(),
            _ => &[],
        };
        let fastest = fans.iter().filter_map(|fan| fan.rpm).max();
        Metric {
            label: "Fastest fan".into(),
            series: theme::tokens(cx).series_memory,
            value: fastest.map(|rpm| rpm.get().to_string().into()),
            unit: "RPM".into(),
            detail: match &self.age {
                Some(age) => format!("Last update {age} ago").into(),
                None => fan_summary(fans).into(),
            },
            level: Level::Normal,
            history: self.history.fans.known(),
        }
    }

    fn history_card(&self, plot: Pixels, cx: &App) -> AnyElement {
        let state = match self.thermal() {
            None if !self.monitoring => CardState::Empty(MONITORING_OFF.into()),
            None => CardState::Loading,
            _ if self
                .history
                .slots
                .iter()
                .all(|slot| slot.series.known().is_empty()) =>
            {
                CardState::Empty("No history yet".into())
            }
            _ => CardState::Ready(history_chart(&self.history, plot, cx).into_any_element()),
        };
        card("Temperature history", state, cx).into_any_element()
    }

    fn power_modes(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.missing_thermal("retry-modes", cx).unwrap_or_else(|| {
            let (modes, current) = match self.thermal() {
                Some(Ok(read)) => listed_modes(
                    read.capabilities.is_some_and(|known| known.g_mode),
                    read.snapshot.power_mode.as_ref().map(|mode| mode.raw),
                ),
                _ => listed_modes(false, None),
            };
            let picker = power_mode_picker(&modes, current, &self.reveal).into_any_element();
            self.aged(picker)
        });
        card("Power modes (sample list)", state, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_temperature_is_said_in_words_and_long_names_are_short() {
        let said = |degrees| word(Level::for_temperature(degrees));
        assert_eq!([said(54), said(80), said(95)], ["Normal", "Warm", "Hot"]);
        assert_eq!(short_name("CPU Internal Thermistor"), "CPU");
        assert_eq!(short_name("ESIF sensor 0"), "ESIF sensor 0");
    }
}
