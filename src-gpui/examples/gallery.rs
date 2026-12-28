//! Every shared component in its states, with made-up sample values.
//! Run with `cargo run -p alien-gpui --example gallery`.

use alien_gpui::components::banner::{BannerKind, banner};
use alien_gpui::components::button::secondary_button;
use alien_gpui::components::card::{CardState, card};
use alien_gpui::components::confirm::{Confirmation, confirm};
use alien_gpui::components::locked::locked_control;
use alien_gpui::components::meter::{Level, meter};
use alien_gpui::components::metric_tile::{Metric, metric_tile};
use alien_gpui::components::power_mode::{power_mode_picker, sample_modes};
use alien_gpui::components::reveal::Reveal;
use alien_gpui::components::slider_field::SliderField;
use alien_gpui::components::status_pill::{ControlState, Domains, status_pill};
use alien_gpui::theme::{self, size::*};
use alien_gpui::window;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, SharedString, Window, div, px};

const TITLE: &str = "Component gallery (sample values)";

struct Gallery {
    limit: Entity<SliderField>,
}

impl Gallery {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let limit = cx.new(|cx| SliderField::new("Sample limit", "°C", (60, 100), 95, window, cx));
        limit.update(cx, |field, cx| field.set_value(80, window, cx));
        Self { limit }
    }

    fn cards(cx: &mut Context<Self>) -> impl IntoElement {
        let states: [(&str, CardState); 5] = [
            ("Ready", CardState::Ready(text("Sample content"))),
            ("Loading", CardState::Loading),
            ("Empty", CardState::Empty("No sample data".into())),
            (
                "Error",
                CardState::Error {
                    message: "Sample error".into(),
                    retry: secondary_button("retry", "Retry", cx).into_any_element(),
                },
            ),
            (
                "Stale",
                CardState::Stale {
                    content: text("Sample content"),
                    age: "12 s".into(),
                },
            ),
        ];
        row().children(
            states
                .into_iter()
                .map(|(title, state)| div().flex_1().child(card(title, state, cx))),
        )
    }

    fn tiles(cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let wave = (0..60).map(|step| 45. + 25. * (step as f32 / 6.).sin());
        let known = Metric {
            label: "CPU temperature".into(),
            series: tokens.series_cpu,
            value: Some("62".into()),
            unit: "°C".into(),
            detail: "Sample".into(),
            level: Level::Normal,
            history: wave.collect(),
        };
        let unknown = Metric {
            label: "GPU temperature".into(),
            series: tokens.series_gpu,
            value: None,
            unit: "°C".into(),
            detail: "Sensor not available".into(),
            level: Level::Normal,
            history: Vec::new(),
        };
        row()
            .child(div().w(px(240.)).child(metric_tile(known, cx)))
            .child(div().w(px(240.)).child(metric_tile(unknown, cx)))
    }

    fn meters(cx: &mut Context<Self>) -> impl IntoElement {
        let samples = [
            ("Normal", Some(62.)),
            ("Warm", Some(84.)),
            ("Hot", Some(97.)),
            ("Unknown", None),
        ];
        row().children(samples.into_iter().map(|(name, value)| {
            let celsius = value.unwrap_or(0.) as i32;
            div().flex_1().child(meter(
                SharedString::from(name),
                name,
                format!("{celsius} °C"),
                value,
                Level::for_temperature(celsius),
                cx,
            ))
        }))
    }
}

fn row() -> gpui_kit::Div {
    div().flex().gap(SPACE_3)
}

fn text(content: &'static str) -> AnyElement {
    div().child(content).into_any_element()
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let domains = Domains {
            cooling: true,
            lighting: true,
            system: false,
        };
        let open_confirm = secondary_button("open-confirm", "Open confirm dialog", cx).on_click(
            |_, window, cx| {
                let confirmation = Confirmation {
                    title: "Apply sample limit".into(),
                    changes: vec!["Limit: 95 °C → 80 °C".into()],
                    action: "Apply limit".into(),
                    destructive: false,
                };
                confirm(confirmation, |_, _| {}, window, cx);
            },
        );
        div()
            .id("gallery")
            .size_full()
            .overflow_y_scroll()
            .p(SPACE_4)
            .flex()
            .flex_col()
            .gap(SPACE_3)
            .bg(cx.theme().background)
            .child(banner(BannerKind::Info, "Sample information", None, cx))
            .child(banner(
                BannerKind::ControlEnabled,
                "Sample: control enabled",
                None,
                cx,
            ))
            .child(banner(
                BannerKind::Error,
                "Sample: the backend failed",
                None,
                cx,
            ))
            .child(Self::cards(cx))
            .child(Self::tiles(cx))
            .child(Self::meters(cx))
            .child(power_mode_picker(
                &sample_modes(),
                Some(1),
                &Reveal::default(),
            ))
            .child(div().w(px(480.)).child(self.limit.clone()))
            .child(
                row()
                    .items_center()
                    .child(status_pill(ControlState::ReadOnly, cx))
                    .child(status_pill(ControlState::Enabled(domains), cx))
                    .child(locked_control(
                        "locked-apply",
                        "Apply",
                        "Read-only. Enable control to apply.",
                        window,
                        cx,
                    ))
                    .child(open_confirm),
            )
    }
}

fn main() -> std::process::ExitCode {
    window::run(|cx| {
        window::open_or_quit(TITLE, cx, |window, cx| {
            cx.new(|cx| Gallery::new(window, cx))
        })
    })
}
