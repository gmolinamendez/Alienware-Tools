//! The "Change lights" card: one colour and brightness for the lights the app
//! is sure of. The first press asks; nothing is saved, and nothing is sent
//! without a press.

use alien_core::Rgb;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _,
};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, SharedString, Subscription, Window, div, px};

use super::Page;
use super::canvas::{heading, note};
use super::controls::{picked, to_hsla};
use crate::components::button::secondary_button;
use crate::components::confirm::{Confirmation, confirm};
use crate::components::explain::explain;
use crate::components::explanations::lighting as texts;
use crate::components::slider_field::{DraftChanged, SliderField};
use crate::service::{self, LightPhase, LightPlan, Request};
use crate::theme::size::*;

const TITLE: &str = "Change lights";
const CHANGING: &str = "Changing...";
const QUESTION: &str = "Change the lights?";
const NO_WAY_BACK: &str = "The app cannot read the present colours, so it cannot put them back.";
const NAMES_UNCHECKED: &str =
    "The light names come from a list for this model and may not match your laptop.";
const FULL: i32 = 100;

const COLOURS: [(&str, Rgb); 6] = [
    ("White", rgb(255, 255, 255)),
    ("Red", rgb(255, 0, 0)),
    ("Orange", rgb(255, 128, 0)),
    ("Green", rgb(0, 255, 0)),
    ("Blue", rgb(0, 0, 255)),
    ("Purple", rgb(160, 0, 255)),
];

const fn rgb(red: u8, green: u8, blue: u8) -> Rgb {
    Rgb { red, green, blue }
}

/// What the card holds until the button is pressed.
pub(super) struct Change {
    colour: Rgb,
    own: Entity<ColorPickerState>,
    brightness: Entity<SliderField>,
    /// A confirmed press, sent once the service is ready.
    waiting: Option<(Rgb, u8)>,
    _subscriptions: [Subscription; 2],
}

impl Change {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Page>) -> Self {
        let colour = COLOURS[0].1;
        let own = cx.new(|cx| ColorPickerState::new(window, cx).default_value(to_hsla(colour)));
        let brightness =
            cx.new(|cx| SliderField::new("Brightness", "%", (0, FULL), FULL, window, cx));
        let on_own = cx.subscribe_in(
            &own,
            window,
            |page, state, event: &ColorPickerEvent, window, cx| {
                if let Some(colour) = picked(state, event, window, cx) {
                    page.change.colour = colour;
                    cx.notify();
                }
            },
        );
        let on_brightness = cx.subscribe_in(
            &brightness,
            window,
            |_, field, event: &DraftChanged, window, cx| {
                // The lights cannot be read, so no mark claims what they have now.
                let value = event.0;
                field.update(cx, |field, cx| field.set_applied(value, window, cx));
                cx.notify();
            },
        );
        Self {
            colour,
            own,
            brightness,
            waiting: None,
            _subscriptions: [on_own, on_brightness],
        }
    }
}

impl Page {
    /// Sends a confirmed press once the permission is there, and drops it if
    /// the permission was refused.
    pub(super) fn send_waiting_lights(&mut self, cx: &mut Context<Self>) {
        let phase = service::state(cx).read(cx).light_phase();
        if phase == LightPhase::Enabling {
            return;
        }
        let Some((colour, brightness)) = self.change.waiting.take() else {
            return;
        };
        if phase == LightPhase::On {
            service::send(Request::SetLights { colour, brightness }, cx);
        }
    }

    /// `None` until the lights have been read.
    pub(super) fn change_card(&self, cx: &mut Context<Self>) -> Option<gpui_kit::AnyElement> {
        let service = service::state(cx);
        let service = service.read(cx);
        let plan = service.light_plan()?;
        let writing = service.light_writing();
        // A read that is running may change what there is to ask about.
        let reading = service.lighting().loading();
        let busy = writing || reading || service.light_phase() == LightPhase::Enabling;
        let result = service.light_result().map(|result| result.message());
        let theme = cx.theme();
        let card = div()
            .debug_selector(|| "change-lights".into())
            .flex_none()
            .p(SPACE_3)
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.group_box)
            .flex()
            .flex_col()
            .gap(SPACE_2)
            .child(heading(TITLE));
        if let Some(refusal) = plan.refusal() {
            let why = format!("Nothing can be changed: {refusal}.");
            return Some(card.child(note(why, cx)).into_any_element());
        }
        let label = if writing { CHANGING } else { TITLE };
        let button = secondary_button("change-lights-press", label, cx)
            .primary()
            .debug_selector(|| "change-lights-press".into())
            .disabled(busy)
            .on_click(cx.listener(|page, _, window, cx| page.press_change(window, cx)));
        let button = explain("explain-change", TITLE, texts::CHANGE_LIGHTS, button);
        let result = result.map(|text| {
            div()
                .debug_selector(|| "light-result".into())
                .child(SharedString::from(text))
        });
        Some(
            card.child(self.colour_row(cx))
                .child(self.brightness_row(cx))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(SPACE_3)
                        .child(button)
                        .children(result),
                )
                .into_any_element(),
        )
    }

    fn colour_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let buttons: Vec<_> = COLOURS
            .iter()
            .enumerate()
            .map(|(index, &(name, colour))| {
                let chosen = self.change.colour == colour;
                let button = colour_button(index, name, colour, chosen, cx).on_click(cx.listener(
                    move |page, _, _, cx| {
                        page.change.colour = colour;
                        cx.notify();
                    },
                ));
                explain(("explain-colour", index), name, texts::PICK_COLOUR, button)
            })
            .collect();
        let own = ColorPicker::new(&self.change.own).label("Own colour");
        // Above, where it does not cover the open picker.
        let own = explain("explain-own-colour", "Own colour", texts::OWN_COLOUR, own).above();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(SPACE_2)
            .children(buttons)
            .child(own)
    }

    fn brightness_row(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let off = self.change.brightness.read(cx).value() == 0;
        let slider = self.change.brightness.clone();
        let slider = explain(
            "explain-brightness",
            "Brightness",
            texts::BRIGHTNESS,
            slider,
        );
        div()
            .flex()
            .items_center()
            .gap(SPACE_3)
            .child(div().w(px(420.)).max_w_full().child(slider))
            .children(off.then(|| div().child("Off")))
    }

    fn press_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let colour = self.change.colour;
        let value = self.change.brightness.read(cx).value();
        let brightness = u8::try_from(value.clamp(0, FULL)).unwrap_or(u8::MAX);
        let service = service::state(cx);
        let service = service.read(cx);
        if service.light_phase() == LightPhase::On {
            service::send(Request::SetLights { colour, brightness }, cx);
            return;
        }
        let Some(plan) = service.light_plan() else {
            return;
        };
        let confirmation = Confirmation {
            title: QUESTION.into(),
            changes: question_lines(&plan),
            action: TITLE.into(),
            destructive: false,
        };
        let page = cx.entity();
        let yes = move |window: &mut Window, cx: &mut App| {
            page.update(cx, |page, cx| {
                // The service compares with its plan now, not with the one the
                // question showed: if the two differ, the question comes again.
                if service::state(cx).read(cx).light_plan().as_ref() != Some(&plan) {
                    page.press_change(window, cx);
                    return;
                }
                page.change.waiting = Some((colour, brightness));
                service::send(Request::EnableLightWrites, cx);
            });
        };
        confirm(confirmation, yes, window, cx);
    }
}

/// A square of the colour and its name. The chosen one has a tick and a thicker
/// edge, so that colour is not the only sign.
fn colour_button(index: usize, name: &'static str, colour: Rgb, chosen: bool, cx: &App) -> Button {
    let theme = cx.theme();
    let square = div()
        .size(SPACE_4)
        .flex_shrink_0()
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.input)
        .bg(to_hsla(colour));
    let content = div()
        .flex()
        .items_center()
        .gap(SPACE_2)
        .child(square)
        .child(name)
        .when(chosen, |content| {
            let tick = div()
                .debug_selector(move || format!("colour-chosen-{index}"))
                .child(Icon::new(IconName::Check));
            content.child(tick)
        });
    Button::new(("colour", index))
        .large()
        .h(CONTROL_HEIGHT)
        .px(SPACE_3)
        .border_1()
        .border_color(theme.input)
        .when(chosen, |button| {
            button.border_2().border_color(theme.primary)
        })
        .selected(chosen)
        .accessibility_label(name)
        .debug_selector(move || format!("colour-{index}"))
        .child(content)
}

/// What the user agrees to, with every light that stays as it is.
fn question_lines(plan: &LightPlan) -> Vec<SharedString> {
    let left_out = plan.left_out.iter();
    let left_out = left_out.map(|light| format!("{}: {}", light.name, light.why.reason()).into());
    let names = plan.names_unchecked().then(|| NAMES_UNCHECKED.into());
    std::iter::once(NO_WAY_BACK.into())
        .chain(left_out)
        .chain(names)
        .collect()
}
