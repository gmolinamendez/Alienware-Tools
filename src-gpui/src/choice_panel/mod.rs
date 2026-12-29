//! The four choices as one view, with what is in force and how the latest press
//! went. Any page can embed it. Nothing is written before its one
//! confirmation.

mod press;
mod presses;
mod request;
mod result;
#[cfg(test)]
mod tests;
mod view;

use gpui_kit::{Context, Entity, Subscription};

use self::presses::Presses;

pub(crate) use press::{apply_now, set_up_power_modes};
pub(crate) use presses::forget as forget_press;
pub(crate) use request::request_for;
pub(crate) use result::{boost_problem, gaming_result};
pub(crate) use view::{choice_in_force, setting_up_helps};

/// Where "Custom" leads from the panel's page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Custom {
    /// The page draws it under the panel.
    Here,
    /// It is on the Fans page.
    OnFans,
}

pub(crate) struct ChoicePanel {
    presses: Entity<Presses>,
    custom: Custom,
    /// Whether what "Custom" opens is shown. The page draws that part.
    custom_open: bool,
    /// The page has still to focus its list of power modes.
    focus_modes: bool,
    _presses_changed: Subscription,
}

impl ChoicePanel {
    pub(crate) fn new(custom: Custom, cx: &mut Context<Self>) -> Self {
        let presses = presses::shared(cx);
        let presses_changed = cx.observe(&presses, |panel: &mut Self, _, cx| {
            panel.open_if_asked(cx);
            cx.notify();
        });
        let mut panel = Self {
            presses,
            custom,
            custom_open: false,
            focus_modes: false,
            _presses_changed: presses_changed,
        };
        panel.open_if_asked(cx);
        panel
    }

    pub(crate) fn custom_open(&self) -> bool {
        self.custom_open
    }

    pub(crate) fn show_custom(&mut self, cx: &mut Context<Self>) {
        self.custom_open = true;
        cx.notify();
    }

    /// Whether the list of power modes is to be focused now. Said once.
    pub(crate) fn take_focus_modes(&mut self) -> bool {
        std::mem::take(&mut self.focus_modes)
    }

    fn open_if_asked(&mut self, cx: &mut Context<Self>) {
        if self.custom != Custom::Here {
            return;
        }
        let (custom, modes) = self.presses.update(cx, |presses, _| {
            (
                std::mem::take(&mut presses.wants_custom),
                std::mem::take(&mut presses.wants_modes),
            )
        });
        self.focus_modes |= modes;
        if custom || modes {
            self.show_custom(cx);
        }
    }
}
