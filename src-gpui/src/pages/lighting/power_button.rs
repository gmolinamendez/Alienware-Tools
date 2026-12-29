//! The "Power button colour" section, closed until opened: two colours the
//! laptop keeps. Every save asks first, and nothing is chosen beforehand,
//! because the present colours cannot be read.

use alien_backend::power_button_warning;
use alien_core::Rgb;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::color_picker::{ColorPickerEvent, ColorPickerState};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Entity, SharedString, Subscription, Window, div};

use super::Page;
use super::canvas::note;
use super::controls::picked;
use super::swatches::{Row, exact};
use crate::components::button::secondary_button;
use crate::components::confirm::{Confirmation, confirm};
use crate::components::explain::explain;
use crate::components::explanations::lighting as texts;
use crate::components::section::{section_frame, section_header};
use crate::service::{self, LightPhase, PowerPlan, Request, power_chain};
use crate::theme::size::*;

const TITLE: &str = "Power button colour";
const SAVE: &str = "Save to power button";
const SAVING: &str = "Saving...";
/// On API 4 every state of the button holds both colours.
const ONE_STEADY: &str = "For one steady colour, choose the same colour twice.";
const CHOOSE_BOTH: &str = "Choose both colours first.";
const QUESTION: &str = "Save these colours to the power button?";
const ACTION: &str = "Save colours";
const NO_WAY_BACK: &str = "The old colours cannot be read, so they cannot be put back.";
/// The row's key, and its name.
const ROWS: [(&str, &str); 2] = [("plugged", "Plugged in"), ("battery", "On battery")];

pub(super) struct PowerCard {
    open: bool,
    chosen: [Option<Rgb>; 2],
    own: [Entity<ColorPickerState>; 2],
    _subscriptions: [Subscription; 2],
}

impl PowerCard {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Page>) -> Self {
        let own = [(); 2].map(|()| cx.new(|cx| ColorPickerState::new(window, cx)));
        let subscriptions = [0, 1].map(|row| {
            cx.subscribe_in(
                &own[row],
                window,
                move |page, state, event: &ColorPickerEvent, window, cx| {
                    if let Some(colour) = picked(state, event, window, cx) {
                        page.power_card.chosen[row] = Some(colour);
                        cx.notify();
                    }
                },
            )
        });
        Self {
            open: false,
            chosen: [None; 2],
            own,
            _subscriptions: subscriptions,
        }
    }
}

/// How the latest save ended.
fn result_line(cx: &App) -> Option<gpui_kit::Div> {
    let service = service::state(cx);
    let text = service.read(cx).power_result()?.message();
    let line = div().debug_selector(|| "power-result".into());
    Some(line.child(SharedString::from(text)))
}

/// What a closed section has to say.
fn status(cx: &App) -> Option<gpui_kit::Div> {
    if service::state(cx).read(cx).power_saving() {
        return Some(div().child(SAVING));
    }
    result_line(cx)
}

impl Page {
    /// `None` on a laptop with no power button the app can write.
    pub(super) fn power_button_section(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let plan = service::state(cx).read(cx).power_plan()?;
        let open = self.power_card.open;
        let header = section_header("power-button", TITLE.into(), open)
            .debug_selector(|| "power-button-header".into())
            .on_click(cx.listener(|page, _, _, cx| {
                page.power_card.open = !page.power_card.open;
                cx.notify();
            }));
        let header = explain("explain-power-section", TITLE, texts::POWER_SECTION, header);
        let body = open.then(|| self.power_body(&plan, cx));
        // Closed, a save that runs or has ended still says so.
        let closed = (!open).then(|| status(cx)).flatten();
        Some(
            section_frame(cx)
                .flex_none()
                .debug_selector(|| "power-button".into())
                .child(header)
                .children(body)
                .children(closed.map(|line| div().px(SPACE_3).pb(SPACE_2).child(line)))
                .into_any_element(),
        )
    }

    fn power_body(&self, plan: &PowerPlan, cx: &mut Context<Self>) -> AnyElement {
        let service = service::state(cx);
        let service = service.read(cx);
        let saving = service.power_saving();
        let busy = service.light_writing()
            || service.lighting().loading()
            || service.light_phase() == LightPhase::Enabling;
        let result = result_line(cx);
        let body = div().px(SPACE_3).pb(SPACE_2).flex().flex_col().gap(SPACE_2);
        if let Some(refusal) = plan.refusal() {
            let why = format!("Nothing can be saved: {refusal}.");
            return body
                .child(note(why, cx))
                .children(result)
                .into_any_element();
        }
        let rows: Vec<_> = (0..ROWS.len())
            .map(|row| self.power_row(row, cx).into_any_element())
            .collect();
        let missing = self.power_card.chosen.contains(&None);
        let label = if saving { SAVING } else { SAVE };
        let button = secondary_button("power-save", label, cx)
            .primary()
            .debug_selector(|| "power-save".into())
            .disabled(busy || missing)
            .on_click(cx.listener(|page, _, window, cx| page.press_save(window, cx)));
        let button = explain("explain-power-save", SAVE, texts::SAVE_POWER, button);
        let muted = cx.theme().muted_foreground;
        let hint = missing.then(|| div().text_color(muted).child(CHOOSE_BOTH));
        let advice = (plan.api_version == Some(4)).then(|| {
            let line = note(ONE_STEADY.to_owned(), cx);
            div().debug_selector(|| "power-advice".into()).child(line)
        });
        body.children(advice)
            .children(rows)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(SPACE_3)
                    .child(button)
                    .children(hint)
                    .children(result),
            )
            .into_any_element()
    }

    fn power_row(&self, row: usize, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (key, name) = ROWS[row];
        let colours = Row {
            key,
            said: Some(name),
            chosen: self.power_card.chosen[row],
            own: &self.power_card.own[row],
            explanation: texts::PICK_POWER_COLOUR,
        }
        .show(
            move |page, colour, cx| {
                page.power_card.chosen[row] = Some(colour);
                cx.notify();
            },
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap(SPACE_1)
            .child(name)
            .child(colours)
    }

    /// Asks with the colours and the button as they are now, and sends exactly
    /// those.
    fn press_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let [Some(plugged_in), Some(on_battery)] = self.power_card.chosen else {
            return;
        };
        let Some(shown) = service::state(cx).read(cx).power_plan() else {
            return;
        };
        let chain = power_chain(plugged_in, on_battery);
        let warning = chain
            .ok()
            .and_then(|chain| power_button_warning(&chain, shown.api_version).ok());
        // Without the warning there is nothing the user could agree to.
        let Some(warning) = warning else {
            return;
        };
        let confirmation = Confirmation {
            title: QUESTION.into(),
            changes: vec![
                format!("{}: {}", ROWS[0].1, exact(plugged_in)).into(),
                format!("{}: {}", ROWS[1].1, exact(on_battery)).into(),
                warning.into(),
                NO_WAY_BACK.into(),
            ],
            action: ACTION.into(),
            destructive: true,
        };
        let yes = move |_: &mut Window, cx: &mut App| {
            let shown = shown.clone();
            service::send(
                Request::SetPowerButton {
                    plugged_in,
                    on_battery,
                    shown,
                },
                cx,
            );
        };
        confirm(confirmation, yes, window, cx);
    }
}
