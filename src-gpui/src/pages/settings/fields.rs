//! The library state behind the selects and number inputs.

use alien_core::AppSettings;
use gpui_kit::component::IndexPath;
use gpui_kit::component::input::{
    InputEvent, InputState, MaskPattern, NumberInputEvent, StepAction,
};
use gpui_kit::component::select::{SearchableVec, SelectEvent, SelectState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, SharedString, Subscription, Window};

use super::Page;
use super::values::{Choice, Number};

pub type Options = SearchableVec<SharedString>;

pub struct Fields {
    /// In `Choice::ALL` order.
    selects: [Entity<SelectState<Options>>; 1],
    /// In `Number::ALL` order.
    inputs: [Entity<InputState>; 3],
    _subscriptions: Vec<Subscription>,
}

impl Fields {
    pub fn new(settings: &AppSettings, window: &mut Window, cx: &mut Context<Page>) -> Self {
        let mut subscriptions = Vec::new();
        let selects =
            Choice::ALL.map(|choice| select(choice, settings, &mut subscriptions, window, cx));
        let inputs = Number::ALL
            .map(|number| number_input(number, settings, &mut subscriptions, window, cx));
        Self {
            selects,
            inputs,
            _subscriptions: subscriptions,
        }
    }

    pub fn select(&self, choice: Choice) -> &Entity<SelectState<Options>> {
        &self.selects[choice as usize]
    }

    pub fn input(&self, number: Number) -> &Entity<InputState> {
        &self.inputs[number as usize]
    }
}

fn select(
    choice: Choice,
    settings: &AppSettings,
    subscriptions: &mut Vec<Subscription>,
    window: &mut Window,
    cx: &mut Context<Page>,
) -> Entity<SelectState<Options>> {
    let options: Vec<SharedString> = choice.labels().into_iter().map(Into::into).collect();
    let selected = choice
        .selected(settings)
        .map(|row| IndexPath::default().row(row));
    let state = cx.new(|cx| SelectState::new(SearchableVec::new(options), selected, window, cx));
    subscriptions.push(cx.subscribe(&state, move |page, state, event, cx| {
        let SelectEvent::<Options>::Confirm(Some(_)) = event else {
            return;
        };
        if let Some(index) = state.read(cx).selected_index(cx) {
            page.change(|settings| choice.select(index.row, settings), cx);
        }
    }));
    state
}

fn number_input(
    number: Number,
    settings: &AppSettings,
    subscriptions: &mut Vec<Subscription>,
    window: &mut Window,
    cx: &mut Context<Page>,
) -> Entity<InputState> {
    let value = number.text(number.get(settings));
    let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
    // With its default step the input rewrites its text without telling
    // anyone. Without one it reports the key press and we apply it.
    input.update(cx, |input, cx| input.set_step(None, window, cx));
    // The number mask drops a comma as a thousands mark, so "2,5" seconds
    // would become 25. This field takes the text as typed.
    if number == Number::PollingInterval {
        input.update(cx, |input, cx| {
            input.set_mask_pattern(MaskPattern::None, window, cx);
        });
    }
    // Typed text is read when the user leaves the field or presses Enter, so
    // a half-typed number is not clamped.
    subscriptions.push(
        cx.subscribe_in(&input, window, move |page, input, event, window, cx| {
            if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                let typed = input.read(cx).value();
                page.set_number(number, number.parse(&typed), window, cx);
            }
        }),
    );
    subscriptions.push(
        cx.subscribe_in(&input, window, move |page, _, event, window, cx| {
            let NumberInputEvent::Step(action) = event;
            let current = number.get(super::settings(cx));
            let next = match action {
                StepAction::Increment => current.saturating_add(number.step()),
                StepAction::Decrement => current.saturating_sub(number.step()),
            };
            let (min, max) = number.range();
            page.set_number(number, Some(next.clamp(min, max)), window, cx);
        }),
    );
    input
}

impl Page {
    /// Stores `value`, or keeps the old one if the text was not a number, and
    /// shows the stored value in the input.
    pub(super) fn set_number(
        &mut self,
        number: Number,
        value: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(value) = value {
            self.change(|settings| number.set(settings, value), cx);
        }
        let stored = number.get(super::settings(cx));
        self.write_input(number, stored, window, cx);
    }

    /// Shows newly saved values. An input whose value did not change is left
    /// alone, so that a notification does not wipe half-typed text.
    pub(super) fn fill_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = super::settings(cx).clone();
        for number in Number::ALL {
            let value = number.get(&settings);
            if value != number.get(&self.filled) {
                self.write_input(number, value, window, cx);
            }
        }
        for choice in Choice::ALL {
            let selected = choice.selected(&settings);
            if selected != choice.selected(&self.filled) {
                let index = selected.map(|row| IndexPath::default().row(row));
                self.fields.select(choice).update(cx, |select, cx| {
                    select.set_selected_index(index, window, cx)
                });
            }
        }
        self.filled = settings;
        cx.notify();
    }

    fn write_input(&self, number: Number, value: u32, window: &mut Window, cx: &mut Context<Self>) {
        let text = number.text(value);
        self.fields.input(number).update(cx, |input, cx| {
            if input.value().as_ref() != text {
                input.set_value(text, window, cx);
            }
        });
    }
}
