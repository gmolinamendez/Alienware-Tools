//! The four choices as one view, with what is in force and how the latest press
//! went. Any page can embed it. Nothing is written before its one
//! confirmation.

mod press;
mod request;
mod result;
mod view;

use gpui_kit::{Context, Subscription};

use crate::components::simple_choices::SimpleChoice;
use crate::service;

pub(crate) use request::request_for;

pub(crate) struct ChoicePanel {
    /// A choice waiting for control to be on.
    pending: Option<SimpleChoice>,
    /// The card behind the latest write, so that its result carries its name.
    pressed: Option<SimpleChoice>,
    was_on: bool,
    /// Whether what "Custom" opens is shown. The page draws that part.
    custom_open: bool,
    _service_changed: Subscription,
}

impl ChoicePanel {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let service = service::state(cx);
        let service_changed = cx.observe(&service, |panel: &mut Self, _, cx| panel.follow(cx));
        let mut panel = Self {
            pending: None,
            pressed: None,
            was_on: false,
            custom_open: false,
            _service_changed: service_changed,
        };
        panel.follow(cx);
        panel
    }

    pub(crate) fn custom_open(&self) -> bool {
        self.custom_open
    }

    pub(crate) fn show_custom(&mut self, cx: &mut Context<Self>) {
        self.custom_open = true;
        cx.notify();
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        self.forget_press_when_off(cx);
        self.apply_pending(cx);
        cx.notify();
    }
}
