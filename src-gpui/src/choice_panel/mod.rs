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

// Both are for the tray icon, which lands on its own branch.
#[allow(unused_imports)]
pub(crate) use press::apply_now;
pub(crate) use presses::forget as forget_press;
pub(crate) use request::request_for;
pub(crate) use result::boost_problem;
#[allow(unused_imports)]
pub(crate) use view::choice_in_force;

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

    fn open_if_asked(&mut self, cx: &mut Context<Self>) {
        if self.custom == Custom::Here
            && self
                .presses
                .update(cx, |presses, _| std::mem::take(&mut presses.wants_custom))
        {
            self.show_custom(cx);
        }
    }
}
