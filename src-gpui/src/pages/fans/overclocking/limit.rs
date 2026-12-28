//! The temperature limit field: a number until the lowest value is known,
//! then a slider over the known range. No lowest value is ever guessed.

use gpui_kit::component::input::{
    InputEvent, InputState, NumberInput, NumberInputEvent, StepAction,
};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, Subscription, Window, div};

use super::super::Page;
use crate::components::slider_field::{DraftChanged, SliderField};
use crate::theme::size::*;

pub(in crate::pages::fans) enum Entry {
    Typed(Entity<InputState>),
    Slider(Entity<SliderField>),
}

pub(in crate::pages::fans) struct LimitField {
    pub(in crate::pages::fans) entry: Entry,
    /// Named by the tool when it refused a value.
    range: Option<(u8, u8)>,
    max: u8,
    /// The limit the machine reported when last looked at.
    read: u8,
    _changed: Vec<Subscription>,
}

/// A typed number that can be sent: nothing above the known highest value.
pub(in crate::pages::fans) fn typed_limit(text: &str, max: u8) -> Option<u8> {
    let value = text.trim().parse().ok()?;
    (1..=max).contains(&value).then_some(value)
}

impl LimitField {
    pub(super) fn new(
        current: u8,
        max: u8,
        range: Option<(u8, u8)>,
        window: &mut Window,
        cx: &mut Context<Page>,
    ) -> Self {
        let (entry, changed) = match range {
            Some((min, highest)) => {
                let bounds = (min.into(), highest.into());
                let field = cx.new(|cx| {
                    let label = "Temperature limit";
                    SliderField::new(label, "°C", bounds, current.into(), window, cx)
                });
                let changed = cx.subscribe(&field, |_, _, _: &DraftChanged, cx| cx.notify());
                (Entry::Slider(field), vec![changed])
            }
            None => {
                let input =
                    cx.new(|cx| InputState::new(window, cx).default_value(current.to_string()));
                // With its default step the input rewrites its text without
                // telling anyone. Without one it reports the key press.
                input.update(cx, |input, cx| input.set_step(None, window, cx));
                let typed = cx.subscribe(&input, |_, _, _: &InputEvent, cx| cx.notify());
                let stepped =
                    cx.subscribe_in(&input, window, move |_, input, event, window, cx| {
                        let NumberInputEvent::Step(action) = event;
                        let shown = typed_limit(&input.read(cx).value(), max).unwrap_or(current);
                        let next = match action {
                            StepAction::Increment => shown.saturating_add(1),
                            StepAction::Decrement => shown.saturating_sub(1),
                        };
                        let next = next.clamp(1, max).to_string();
                        input.update(cx, |input, cx| input.set_value(next, window, cx));
                        cx.notify();
                    });
                (Entry::Typed(input), vec![typed, stepped])
            }
        };
        Self {
            entry,
            range,
            max,
            read: current,
            _changed: changed,
        }
    }

    /// The highest value the field takes.
    pub(super) fn highest(&self) -> u8 {
        self.range.map_or(self.max, |(_, highest)| highest)
    }

    pub(in crate::pages::fans) fn picked(&self, cx: &Context<Page>) -> Option<u8> {
        match &self.entry {
            Entry::Typed(input) => typed_limit(&input.read(cx).value(), self.max),
            Entry::Slider(field) => u8::try_from(field.read(cx).value()).ok(),
        }
    }

    pub(in crate::pages::fans) fn set(
        &self,
        value: u8,
        window: &mut Window,
        cx: &mut Context<Page>,
    ) {
        match &self.entry {
            Entry::Typed(input) => input.update(cx, |input, cx| {
                input.set_value(value.to_string(), window, cx);
            }),
            Entry::Slider(field) => field.update(cx, |field, cx| {
                field.set_value(value.into(), window, cx);
            }),
        }
        cx.notify();
    }

    /// Follows the machine. What the user entered is kept if it still fits.
    pub(in crate::pages::fans) fn follow(
        &mut self,
        current: u8,
        max: u8,
        range: Option<(u8, u8)>,
        window: &mut Window,
        cx: &mut Context<Page>,
    ) {
        let edited = self.picked(cx).filter(|&picked| picked != self.read);
        if (max, range) != (self.max, self.range) {
            *self = Self::new(current, max, range, window, cx);
            let lowest = range.map_or(1, |(lowest, _)| lowest);
            if let Some(value) = edited.filter(|value| (lowest..=self.highest()).contains(value)) {
                self.set(value, window, cx);
            }
            return;
        }
        if current == std::mem::replace(&mut self.read, current) {
            return;
        }
        match &self.entry {
            Entry::Slider(field) => field.update(cx, |field, cx| {
                field.set_applied(current.into(), window, cx);
            }),
            Entry::Typed(_) if edited.is_none() => self.set(current, window, cx),
            Entry::Typed(_) => {}
        }
    }

    pub(super) fn element(&self, cx: &Context<Page>) -> AnyElement {
        let input = match &self.entry {
            Entry::Slider(field) => return field.clone().into_any_element(),
            Entry::Typed(input) => input,
        };
        let muted = cx.theme().muted_foreground;
        let note = |text: String| div().text_size(TYPE_LABEL).text_color(muted).child(text);
        let unusable = self.picked(cx).is_none() && !input.read(cx).value().trim().is_empty();
        div()
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .child("Temperature limit")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(SPACE_2)
                    .child(
                        // The input ignores a width of its own.
                        div().w(NUMBER_INPUT_WIDTH).child(
                            NumberInput::new(input)
                                .stepper(false)
                                .large()
                                .h(CONTROL_HEIGHT),
                        ),
                    )
                    .child("°C")
                    .child(note(format!("Highest: {} °C", self.max))),
            )
            .when(unusable, |field| {
                let warning = cx.theme().warning;
                let text = format!("Enter a whole number up to {}.", self.max);
                field.child(div().text_color(warning).child(text))
            })
            .into_any_element()
    }
}
