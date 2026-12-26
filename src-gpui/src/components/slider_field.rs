use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, EventEmitter, SharedString, Subscription, Window, div, px, relative,
};

use crate::theme::size::*;

/// The draft value changed. Nothing is applied by this component.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DraftChanged(pub i32);

/// A slider paired with a numeric input. It edits a draft and marks the
/// applied value on the track when the two differ.
pub struct SliderField {
    label: SharedString,
    unit: SharedString,
    min: i32,
    max: i32,
    value: i32,
    applied: i32,
    slider: Entity<SliderState>,
    input: Entity<InputState>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<DraftChanged> for SliderField {}

impl SliderField {
    /// `min` must not exceed `max`; `applied` is clamped into the range.
    pub fn new(
        label: impl Into<SharedString>,
        unit: impl Into<SharedString>,
        (min, max): (i32, i32),
        applied: i32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let applied = applied.clamp(min, max);
        let slider = cx.new(|_| {
            SliderState::new()
                .min(min as f32)
                .max(max as f32)
                .step(1.)
                .default_value(applied as f32)
        });
        let input = cx.new(|cx| InputState::new(window, cx).default_value(applied.to_string()));
        let on_slide = cx.subscribe_in(&slider, window, |field, _, event, window, cx| {
            let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
            field.set_value(value.start().round() as i32, window, cx);
        });
        // Typed text is read when the user leaves the field or presses Enter,
        // so a half-typed number is not clamped.
        let on_type = cx.subscribe_in(&input, window, |field, input, event, window, cx| {
            if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                let typed = input.read(cx).value();
                let value = parse_clamped(&typed, field.min, field.max).unwrap_or(field.value);
                field.set_value(value, window, cx);
            }
        });
        Self {
            label: label.into(),
            unit: unit.into(),
            min,
            max,
            value: applied,
            applied,
            slider,
            input,
            _subscriptions: [on_slide, on_type],
        }
    }

    pub fn value(&self) -> i32 {
        self.value
    }

    pub fn set_value(&mut self, value: i32, window: &mut Window, cx: &mut Context<Self>) {
        let value = value.clamp(self.min, self.max);
        let changed = value != self.value;
        self.value = value;
        self.slider.update(cx, |slider, cx| {
            if slider.value().start() != value as f32 {
                slider.set_value(value as f32, window, cx);
            }
        });
        self.input.update(cx, |input, cx| {
            if input.value().as_ref() != value.to_string() {
                input.set_value(value.to_string(), window, cx);
            }
        });
        if changed {
            cx.emit(DraftChanged(value));
            cx.notify();
        }
    }
}

fn parse_clamped(text: &str, min: i32, max: i32) -> Option<i32> {
    text.trim()
        .parse::<i32>()
        .ok()
        .map(|value| value.clamp(min, max))
}

impl Render for SliderField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let differs = self.value != self.applied;
        let span = (self.max - self.min).max(1) as f32;
        let applied_at = (self.applied - self.min) as f32 / span;
        div()
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .child(
                div()
                    .flex()
                    .gap(SPACE_2)
                    .child(div().flex_1().child(self.label.clone()))
                    .when(differs, |row| {
                        row.child(
                            div()
                                .text_size(TYPE_LABEL)
                                .text_color(theme.muted_foreground)
                                .child(format!("Applied {} {}", self.applied, self.unit)),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(SPACE_3)
                    .child(
                        div()
                            .flex_1()
                            .relative()
                            .child(
                                Slider::new(&self.slider).accessibility_label(self.label.clone()),
                            )
                            .when(differs, |track| {
                                track.child(
                                    div()
                                        .absolute()
                                        .left(relative(applied_at))
                                        .top_0()
                                        .bottom_0()
                                        .w(px(2.))
                                        .bg(theme.muted_foreground),
                                )
                            }),
                    )
                    .child(Input::new(&self.input).w(px(72.)).h(CONTROL_HEIGHT))
                    .child(div().w(SPACE_6).child(self.unit.clone())),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::TestAppContext;

    #[test]
    fn typed_text_is_clamped_or_rejected() {
        assert_eq!(parse_clamped(" 42 ", 0, 100), Some(42));
        assert_eq!(parse_clamped("250", 0, 100), Some(100));
        assert_eq!(parse_clamped("-5", 0, 100), Some(0));
        assert_eq!(parse_clamped("warm", 0, 100), None);
    }

    #[gpui_kit::test]
    fn setting_a_value_clamps_it(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (field, cx) = cx.add_window_view(|window, cx| {
            SliderField::new("Limit", "C", (60, 100), 95, window, cx)
        });
        field.update_in(cx, |field, window, cx| field.set_value(200, window, cx));
        field.update(cx, |field, _| assert_eq!(field.value(), 100));
    }
}
