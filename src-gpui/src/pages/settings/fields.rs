//! The library state behind the selects and number inputs.

use gpui_kit::component::IndexPath;
use gpui_kit::component::input::{InputEvent, InputState, NumberInputEvent, StepAction};
use gpui_kit::component::select::{SearchableVec, SelectEvent, SelectState};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, SharedString, Subscription, Window};

use super::Page;
use super::draft::{Choice, Draft, Number};

pub type Options = SearchableVec<SharedString>;

pub struct Fields {
    /// In `Choice::ALL` order.
    selects: [Entity<SelectState<Options>>; 1],
    /// In `Number::ALL` order.
    inputs: [Entity<InputState>; 3],
    _subscriptions: Vec<Subscription>,
}

impl Fields {
    pub fn new(draft: &Draft, window: &mut Window, cx: &mut Context<Page>) -> Self {
        let mut subscriptions = Vec::new();
        let selects =
            Choice::ALL.map(|choice| select(choice, draft, &mut subscriptions, window, cx));
        let inputs =
            Number::ALL.map(|number| number_input(number, draft, &mut subscriptions, window, cx));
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
    draft: &Draft,
    subscriptions: &mut Vec<Subscription>,
    window: &mut Window,
    cx: &mut Context<Page>,
) -> Entity<SelectState<Options>> {
    let options: Vec<SharedString> = choice.labels().into_iter().map(Into::into).collect();
    let selected = choice
        .selected(draft)
        .map(|row| IndexPath::default().row(row));
    let state = cx.new(|cx| SelectState::new(SearchableVec::new(options), selected, window, cx));
    subscriptions.push(cx.subscribe(&state, move |page, state, event, cx| {
        let SelectEvent::<Options>::Confirm(Some(_)) = event else {
            return;
        };
        if let Some(index) = state.read(cx).selected_index(cx) {
            choice.select(index.row, &mut page.draft);
            cx.notify();
        }
    }));
    state
}

fn number_input(
    number: Number,
    draft: &Draft,
    subscriptions: &mut Vec<Subscription>,
    window: &mut Window,
    cx: &mut Context<Page>,
) -> Entity<InputState> {
    let value = *number.value_mut(&mut draft.clone());
    let input = cx.new(|cx| InputState::new(window, cx).default_value(value.to_string()));
    // With its default step the input rewrites its text without telling
    // anyone. Without one it reports the key press and we apply it.
    input.update(cx, |input, cx| input.set_step(None, window, cx));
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
            let current = *number.value_mut(&mut page.draft);
            let next = match action {
                StepAction::Increment => current.saturating_add(1),
                StepAction::Decrement => current.saturating_sub(1),
            };
            page.set_number(number, number.parse(&next.to_string()), window, cx);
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
        let stored = number.value_mut(&mut self.draft);
        *stored = value.unwrap_or(*stored);
        let text = stored.to_string();
        self.fields.input(number).update(cx, |input, cx| {
            if input.value().as_ref() != text {
                input.set_value(text, window, cx);
            }
        });
        cx.notify();
    }
}
