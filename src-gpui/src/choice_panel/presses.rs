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
    /// The list of power modes was asked for and the Fans page has not gone
    /// there yet.
    pub(super) wants_modes: bool,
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

/// Something else is writing now, so the line under the cards is no longer
/// about the card pressed before it.
pub(crate) fn forget(cx: &mut App) {
    shared(cx).update(cx, |presses, cx| {
        presses.pressed = None;
        cx.notify();
    });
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
            wants_modes: false,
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
