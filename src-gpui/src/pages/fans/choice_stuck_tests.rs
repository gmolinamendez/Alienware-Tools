//! A card applied, and then turning control off gets stuck.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use alien_backend::{
    BackendError, Command, MockBackend, PlanBoost, PlanWrite, ReadBackend, ThermalWriter, Written,
};
use alien_core::{Capabilities, LightingInventory, ThermalSnapshot};
use gpui_kit::prelude::*;
use gpui_kit::{KeyUpEvent, Keystroke, TestAppContext};

use super::Page;
use super::control_tests::until;
use crate::components::simple_choices::SimpleChoice;
use crate::service::{self, Control, Phase, Request};

/// The mock, until told to refuse every write.
#[derive(Default)]
struct Refusing {
    mock: MockBackend,
    refuses: AtomicBool,
}

impl ReadBackend for Refusing {
    fn capabilities(&self) -> Result<Capabilities, BackendError> {
        self.mock.capabilities()
    }

    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.mock.thermal_snapshot()
    }

    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError> {
        self.mock.lighting_inventory()
    }
}

impl ThermalWriter for Refusing {
    fn write(&self, command: &Command) -> Result<Written, BackendError> {
        if self.refuses.load(Ordering::SeqCst) {
            return Err(BackendError::Unavailable);
        }
        self.mock.write(command)
    }

    fn plan_boost(&self, plan: Option<&str>) -> Result<PlanBoost, BackendError> {
        self.mock.plan_boost(plan)
    }

    fn write_plan(&self, write: &PlanWrite) -> Result<(), BackendError> {
        self.mock.write_plan(write)
    }

    fn settled_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.mock.settled_snapshot()
    }

    fn loop_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.mock.loop_snapshot()
    }

    fn max_read_time(&self) -> Duration {
        self.mock.max_read_time()
    }

    fn g_mode_return_index(&self) -> u8 {
        self.mock.g_mode_return_index()
    }
}

#[gpui_kit::test]
fn nothing_claims_the_card_failed_when_turning_off_gets_stuck(cx: &mut TestAppContext) {
    let backend = Arc::new(Refusing::default());
    let shared = backend.clone();
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init_with_writer(shared, cx);
        service::init(None, cx);
        service::single_copy_held(cx);
        service::send(Request::EnableControl, cx);
    });
    cx.run_until_parked();
    cx.update(|cx| service::send(Request::ApplyPowerMode { index: 1 }, cx));
    until(cx, |control| control.return_mode().is_some());
    let mut page = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Page::new(window, cx));
        page = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    cx.run_until_parked();
    let Some(page) = page else {
        panic!("no page");
    };
    page.update_in(cx, |page, window, cx| {
        page.pick(SimpleChoice::MaximumFans, window, cx);
    });
    cx.run_until_parked();
    for key in ["tab", "enter"] {
        cx.simulate_keystrokes(key);
        if let Ok(keystroke) = Keystroke::parse(key) {
            cx.simulate_event(KeyUpEvent { keystroke });
        }
    }
    until(&mut cx.cx, Control::fans_at_full);

    backend.refuses.store(true, Ordering::SeqCst);
    cx.update(|_, cx| service::send(Request::DisableControl, cx));
    until(&mut cx.cx, |control| {
        matches!(control.phase(), Phase::StuckInManual { .. }) && !control.in_flight()
    });

    let said = page.update(cx, |page, cx| page.result_below_cards(cx));
    assert_eq!(said, None);
}
