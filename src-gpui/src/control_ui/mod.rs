//! Turning cooling control on and off from the window: the status pill and its
//! popover, the enable dialog, and the banners above every page.

mod close;
mod enable;
mod popover;
mod text;
mod written;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Subscription, Window};

use crate::components::banner::{BannerKind, banner};
use crate::components::button::secondary_button;
use crate::components::confirm::{Confirmation, confirm};
use crate::service::{self, Phase, Request};

use text::{Facts, Notice, Offer};

pub(crate) use written::written;

pub struct ControlUi {
    popover_open: bool,
    /// The message the user closed. It stays away until it says something else.
    dismissed: Option<String>,
    was_stuck: bool,
    /// A close is waiting for control to be off. Holds whether curves would
    /// be lost by it.
    close_when_off: Option<bool>,
    _service_changed: Subscription,
}

impl ControlUi {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let service_changed = cx.observe_in(
            &service::state(cx),
            window,
            |ui: &mut Self, _, window, cx| {
                ui.warn_if_stuck(window, cx);
                ui.close_if_off(window, cx);
                cx.notify();
            },
        );
        Self {
            popover_open: false,
            dismissed: None,
            was_stuck: false,
            close_when_off: None,
            _service_changed: service_changed,
        }
    }

    fn set_popover(&mut self, open: bool, cx: &mut Context<Self>) {
        self.popover_open = open;
        cx.notify();
    }

    /// A banner can be overlooked, so getting stuck also opens a dialog, once.
    fn warn_if_stuck(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let phase = service::state(cx).read(cx).control().phase();
        let stuck = matches!(phase, Phase::StuckInManual { .. });
        if stuck && !std::mem::replace(&mut self.was_stuck, true) {
            let at_full = phase
                == Phase::StuckInManual {
                    fans_at_full: Some(true),
                };
            let warning = Confirmation {
                title: "Manual fan mode is still on".into(),
                changes: vec![text::stuck(at_full).into()],
                action: "Try again".into(),
                destructive: true,
            };
            confirm(
                warning,
                |_, cx| service::send(Request::DisableControl, cx),
                window,
                cx,
            );
        }
        self.was_stuck = stuck;
    }

    /// The banner shown above every page, if there is something to say.
    pub fn notice(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let service = service::state(cx);
        let Notice { message, offer } = text::notice(Facts::from(service.read(cx).control()))?;
        if self.dismissed.as_ref() == Some(&message) {
            return None;
        }
        let action = match offer {
            Offer::Retry => secondary_button("retry-disable", "Try again", cx)
                .on_click(|_, _, cx| service::send(Request::DisableControl, cx)),
            Offer::Dismiss => {
                let closed = message.clone();
                secondary_button("dismiss-control", "Dismiss", cx).on_click(cx.listener(
                    move |ui, _, _, cx| {
                        ui.dismissed = Some(closed.clone());
                        cx.notify();
                    },
                ))
            }
        };
        let action = Some(action.into_any_element());
        Some(banner(BannerKind::Error, message, action, cx).into_any_element())
    }

    /// The strip on the tab of a domain that is enabled.
    pub fn enabled_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let phase = service::state(cx).read(cx).control().phase();
        (phase == Phase::On).then(|| {
            let off = secondary_button("strip-disable", "Turn control off", cx)
                .on_click(|_, _, cx| service::send(Request::DisableControl, cx));
            let action = Some(off.into_any_element());
            let message = "Cooling control is on.";
            banner(BannerKind::ControlEnabled, message, action, cx).into_any_element()
        })
    }
}
