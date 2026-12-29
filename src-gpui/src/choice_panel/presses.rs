//! What the latest press is waiting for. There is one for all panels, so that
//! it outlives any page and two pages never tell different stories.

use gpui_kit::{App, AppContext as _, Context, Entity, Global, Subscription};

use crate::components::simple_choices::SimpleChoice;
use crate::service;

pub(super) struct Presses {
    /// A choice waiting for control to be on.
    pub(super) pending: Option<SimpleChoice>,
    /// The card behind the latest write, so that its result carries its name.
    pub(super) pressed: Option<SimpleChoice>,
    pub(super) was_on: bool,
    /// "Custom" was pressed away from the Fans page, which has not opened it yet.
    pub(super) wants_custom: bool,
    _service_changed: Subscription,
}

struct Shared(Entity<Presses>);

impl Global for Shared {}

/// The one every panel uses, made by the first.
pub(super) fn shared(cx: &mut App) -> Entity<Presses> {
    if let Some(shared) = cx.try_global::<Shared>() {
        return shared.0.clone();
    }
    let presses = cx.new(Presses::new);
    cx.set_global(Shared(presses.clone()));
    presses
}

/// Applies a choice with no question, for a caller that knows control is on
/// and so has been confirmed. The panels name its result.
pub(crate) fn apply_confirmed(choice: SimpleChoice, cx: &mut App) {
    shared(cx).update(cx, |presses, cx| presses.confirmed(choice, true, cx));
}

impl Presses {
    fn new(cx: &mut Context<Self>) -> Self {
        let service = service::state(cx);
        let service_changed = cx.observe(&service, |presses: &mut Self, _, cx| presses.follow(cx));
        let mut presses = Self {
            pending: None,
            pressed: None,
            was_on: false,
            wants_custom: false,
            _service_changed: service_changed,
        };
        presses.follow(cx);
        presses
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        self.forget_press_when_off(cx);
        self.apply_pending(cx);
        cx.notify();
    }
}
