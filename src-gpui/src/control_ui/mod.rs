//! Turning cooling control on and off from the window: the status pill and its
//! popover, the enable dialog, and the warning when manual mode will not go.
//! The banners and the closing questions are the service's.

mod enable;
mod popover;
mod written;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Subscription, Window};

use crate::components::banner::{BannerKind, banner};
use crate::components::button::secondary_button;
use crate::components::confirm::{Confirmation, confirm};
use crate::service::{self, Phase, Request};

pub(crate) use written::written;

const STUCK: &str = "The computer is, or may be, in manual fan mode.";
const WHAT_NOW: &str = "Try again, or use the G-Mode key on the keyboard.";

pub struct ControlUi {
    popover_open: bool,
    was_stuck: bool,
    had_start_problem: bool,
    _service_changed: Subscription,
}

impl ControlUi {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let service_changed = cx.observe_in(
            &service::state(cx),
            window,
            |ui: &mut Self, _, window, cx| {
                ui.warn_if_stuck(window, cx);
                ui.show_start_problem(cx);
                cx.notify();
            },
        );
        Self {
            popover_open: false,
            was_stuck: false,
            had_start_problem: false,
            _service_changed: service_changed,
        }
    }

    fn set_popover(&mut self, open: bool, cx: &mut Context<Self>) {
        self.popover_open = open;
        cx.notify();
    }

    /// The reason control did not start is in the popover, which the request
    /// closed. It opens again so the reason is seen.
    fn show_start_problem(&mut self, cx: &mut Context<Self>) {
        let problem = service::state(cx)
            .read(cx)
            .control()
            .start_problem()
            .is_some();
        if problem && !std::mem::replace(&mut self.had_start_problem, true) {
            self.popover_open = true;
        }
        self.had_start_problem = problem;
    }

    /// A banner can be overlooked, so getting stuck also opens a dialog, once.
    fn warn_if_stuck(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let phase = service::state(cx).read(cx).control().phase();
        let Phase::StuckInManual { fans_at_full } = phase else {
            self.was_stuck = false;
            return;
        };
        if std::mem::replace(&mut self.was_stuck, true) {
            return;
        }
        let fans = if fans_at_full == Some(true) {
            "The fans are set to full."
        } else {
            "The fans may be low. Watch the temperatures."
        };
        let warning = Confirmation {
            title: "Manual fan mode is still on".into(),
            changes: vec![STUCK.into(), fans.into(), WHAT_NOW.into()],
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
