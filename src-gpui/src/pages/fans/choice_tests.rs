//! The four choices: what is marked, what one press does, and the keyboard.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use alien_backend::{BackendError, MockBackend, ReadBackend};
use alien_core::{Capabilities, LightingInventory, PowerMode, TemperatureReading, ThermalSnapshot};
use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{App, Entity, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};

use super::Page;
use super::choices::request_for;
use super::control_tests::until;
use crate::components::simple_choices::SimpleChoice;
use crate::service::{self, Phase, Request};

/// The mock with a mode another program can change, and optionally no sensor
/// that reads.
struct Other {
    mode: Arc<AtomicU8>,
    silent: bool,
}

impl ReadBackend for Other {
    fn capabilities(&self) -> Result<Capabilities, BackendError> {
        MockBackend::default().capabilities()
    }

    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        let mut snapshot = MockBackend::default().thermal_snapshot()?;
        let raw = self.mode.load(Ordering::Relaxed);
        snapshot.power_mode = Some(PowerMode {
            raw,
            name: String::new(),
        });
        if self.silent {
            let silent = |sensor: &TemperatureReading| TemperatureReading {
                temperature: None,
                ..sensor.clone()
            };
            snapshot.temperatures = snapshot.temperatures.iter().map(silent).collect();
        }
        Ok(snapshot)
    }

    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError> {
        MockBackend::default().lighting_inventory()
    }
}

fn start(cx: &mut TestAppContext, backend: impl FnOnce(&mut App)) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        backend(cx);
        service::init(None, cx);
    });
}

fn open(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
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
    (page, cx)
}

/// Balanced has been applied once, and control is off again.
fn learned(cx: &mut TestAppContext) {
    start(cx, crate::backend::init);
    cx.update(|cx| {
        service::single_copy_held(cx);
        service::send(Request::EnableControl, cx);
    });
    cx.run_until_parked();
    cx.update(|cx| service::send(Request::ApplyPowerMode { index: 1 }, cx));
    until(cx, |control| control.mode_code(1).is_some());
    cx.update(|cx| service::send(Request::DisableControl, cx));
    until(cx, |control| {
        control.phase() == Phase::Off && !control.in_flight()
    });
}

fn written(cx: &mut VisualTestContext) -> (Phase, String) {
    cx.update(|_, cx| {
        let service = service::state(cx);
        let control = service.read(cx).control();
        (control.phase(), format!("{:?}", control.last_write()))
    })
}

fn asking(cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    cx.update(|window, cx| window.has_active_dialog(cx))
}

/// A focused button clicks on key up, so each press needs both halves.
fn press(keys: &'static str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        if let Ok(keystroke) = Keystroke::parse(key) {
            cx.simulate_event(KeyUpEvent { keystroke });
        }
    }
    cx.run_until_parked();
}

fn pick(page: &Entity<Page>, choice: SimpleChoice, cx: &mut VisualTestContext) {
    page.update_in(cx, |page, window, cx| page.pick(choice, window, cx));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn the_mark_follows_the_computer_and_not_the_last_press(cx: &mut TestAppContext) {
    let mode = Arc::new(AtomicU8::new(163));
    let backend = Other {
        mode: mode.clone(),
        silent: false,
    };
    start(cx, |cx| crate::backend::init_with(Arc::new(backend), cx));
    let (page, cx) = open(cx);
    let marked = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| service::send(Request::Refresh, cx));
        cx.run_until_parked();
        page.update(cx, |page, cx| page.selected_choice(cx))
    };

    assert_eq!(marked(cx), Some(SimpleChoice::Quiet));
    mode.store(160, Ordering::Relaxed);
    assert_eq!(marked(cx), Some(SimpleChoice::Balanced));
    mode.store(164, Ordering::Relaxed);
    assert_eq!(marked(cx), None);
}

#[gpui_kit::test]
fn maximum_fans_is_refused_when_no_sensor_reads(cx: &mut TestAppContext) {
    let backend = Other {
        mode: Arc::new(AtomicU8::new(160)),
        silent: true,
    };
    start(cx, |cx| crate::backend::init_with(Arc::new(backend), cx));
    let (page, cx) = open(cx);

    let refused = page.update(cx, |page, cx| {
        let data = page.data.clone()?;
        request_for(SimpleChoice::MaximumFans, &data, cx)?.err()
    });

    assert_eq!(refused, Some("No temperature sensor has a reading."));
}

#[gpui_kit::test]
fn one_press_asks_once_and_cancel_writes_nothing(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);
    let before = written(cx);

    pick(&page, SimpleChoice::Balanced, cx);
    assert!(asking(cx));
    // Cancel has the focus.
    press("enter", cx);

    assert!(!asking(cx), "a second confirmation");
    assert_eq!(written(cx), before);
}

#[gpui_kit::test]
fn confirming_turns_control_on_and_applies(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);

    pick(&page, SimpleChoice::Balanced, cx);
    press("tab enter", cx);
    until(&mut cx.cx, |control| !control.in_flight());

    assert!(!asking(cx), "a second confirmation");
    let (phase, write) = written(cx);
    assert_eq!(phase, Phase::On);
    assert!(
        write.contains("PowerMode") && write.contains("Confirmed"),
        "{write}"
    );
}

#[gpui_kit::test]
fn nothing_is_written_when_control_cannot_be_turned_on(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);
    cx.update(|_, cx| {
        let service = service::state(cx);
        let mut settings = service.read(cx).config().config().settings.clone();
        settings.monitoring.enabled = false;
        service::send(Request::ChangeSettings(Box::new(settings)), cx);
    });
    cx.run_until_parked();
    let before = written(cx);

    pick(&page, SimpleChoice::Balanced, cx);
    press("tab enter", cx);
    until(&mut cx.cx, |control| !control.in_flight());

    assert_eq!(written(cx), before);
}

#[gpui_kit::test]
fn every_card_is_reached_and_pressed_with_the_keyboard(cx: &mut TestAppContext) {
    learned(cx);
    let (page, cx) = open(cx);
    // The nth card, counted from the start of the page.
    let enter_on = |card: usize, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            window.blur(cx);
            (0..card).for_each(|_| window.focus_next(cx));
        });
        press("enter", cx);
    };
    let close = |cx: &mut VisualTestContext| {
        press("escape", cx);
        assert!(!asking(cx));
    };

    // Quiet is not known on the mock, so it asks nothing.
    enter_on(1, cx);
    assert!(!asking(cx));
    enter_on(2, cx);
    assert!(asking(cx), "Balanced");
    close(cx);
    enter_on(3, cx);
    assert!(asking(cx), "Maximum fans");
    close(cx);
    enter_on(4, cx);
    assert!(page.update(cx, |page, _| page.custom_open), "Custom");
}
