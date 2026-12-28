//! The Processor and Overclocking cards.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use alien_backend::{BackendError, MockBackend, ReadBackend};
use alien_core::{
    Capabilities, CpuBoost, LightingInventory, TccReading, TemperatureReading, ThermalSnapshot,
};
use gpui_kit::component::IndexPath;
use gpui_kit::{App, Entity, Focusable as _, Pixels, TestAppContext, VisualTestContext, px, size};

use super::Page;
use super::overclocking::{TccRange, limit_change, profile_change};
use super::processor::{boost_change, mode_name, warns_off};
use crate::service::Request;

/// The mock with a different boost reading, and optionally a crowded machine.
struct Machine {
    boost: Option<CpuBoost>,
    crowded: bool,
    /// The temperature limit the machine reports.
    limit: Arc<AtomicU8>,
}

impl Machine {
    fn new(boost: Option<CpuBoost>) -> Self {
        Self {
            boost,
            crowded: false,
            limit: Arc::new(AtomicU8::new(100)),
        }
    }
}

impl ReadBackend for Machine {
    fn capabilities(&self) -> Result<Capabilities, BackendError> {
        let mut capabilities = MockBackend::default().capabilities()?;
        if self.crowded {
            (capabilities.fan_count, capabilities.sensor_count) = (4, 11);
        }
        Ok(capabilities)
    }

    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        let mut snapshot = MockBackend::default().thermal_snapshot()?;
        if self.crowded {
            snapshot.fans = snapshot.fans.iter().cycle().take(4).cloned().collect();
            let sensor = |number| TemperatureReading {
                name: format!("Sensor {number}"),
                temperature: None,
            };
            snapshot.temperatures = (0..11).map(sensor).collect();
        }
        snapshot.tcc = Some(TccReading {
            current: self.limit.load(Ordering::Relaxed),
            max: 100,
        });
        Ok(snapshot)
    }

    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError> {
        MockBackend::default().lighting_inventory()
    }

    fn cpu_boost(&self) -> Result<CpuBoost, BackendError> {
        self.boost.ok_or(BackendError::Unavailable)
    }
}

fn boost(plugged_in: u32, on_battery: u32) -> Option<CpuBoost> {
    Some(CpuBoost {
        plugged_in,
        on_battery,
    })
}

fn allow_overclocking(cx: &mut App) {
    let service = crate::service::state(cx);
    let mut settings = service.read(cx).config().config().settings.clone();
    settings.cooling.overclocking_controls = true;
    crate::service::send(Request::ChangeSettings(Box::new(settings)), cx);
}

fn page(machine: Machine, cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init_with(Arc::new(machine), cx);
        crate::service::init(None, cx);
        allow_overclocking(cx);
    });
    let (page, cx) = cx.add_window_view(Page::new);
    page.update(cx, |page, cx| {
        page.custom_open = true;
        page.shows_overclocking = true;
        cx.notify();
    });
    cx.run_until_parked();
    (page, cx)
}

fn picked(page: &Entity<Page>, cx: &mut VisualTestContext) -> [Option<usize>; 2] {
    page.update(cx, |page, cx| {
        page.boost_menus
            .as_ref()
            .map(|menus| [menus[0].picked(cx), menus[1].picked(cx)])
            .unwrap_or_default()
    })
}

#[gpui_kit::test]
fn a_failed_boost_read_keeps_the_rest_of_the_page(cx: &mut TestAppContext) {
    let machine = Machine::new(None);
    let (page, cx) = page(machine, cx);

    page.update(cx, |page, _| {
        assert!(page.failure.is_none());
        assert!(page.data.is_some());
        assert!(page.boost.as_ref().is_some_and(Result::is_err));
    });
}

#[gpui_kit::test]
fn a_poll_keeps_a_picked_mode_and_an_edited_limit(cx: &mut TestAppContext) {
    let machine = Machine::new(boost(2, 5));
    let (page, cx) = page(machine, cx);
    // Code 5 is shown by number and selects nothing.
    assert_eq!(picked(&page, cx), [Some(2), None]);
    page.update_in(cx, |page, window, cx| {
        if let Some(menus) = &page.boost_menus {
            let off = Some(IndexPath::default());
            menus[0]
                .state
                .update(cx, |state, cx| state.set_selected_index(off, window, cx));
        }
        if let Some(limit) = &page.overclocking.limit {
            limit
                .field
                .update(cx, |field, cx| field.set_value(90, window, cx));
        }
        crate::service::send(Request::Refresh, cx);
    });
    cx.run_until_parked();

    assert_eq!(picked(&page, cx), [Some(0), None]);
    page.update(cx, |page, cx| {
        let limit = page.overclocking.limit.as_ref();
        assert_eq!(limit.map(|limit| limit.field.read(cx).value()), Some(90));
    });
}

#[test]
fn changes_name_the_old_and_the_new_value() {
    assert_eq!(
        boost_change("Plugged in", 5, Some(0)).as_deref(),
        Some("Plugged in: Other setting (5) → Off")
    );
    assert_eq!(boost_change("Plugged in", 2, Some(2)), None);
    assert_eq!(
        limit_change(95, 90).as_deref(),
        Some("Set the CPU temperature limit: 95 → 90 °C")
    );
    assert_eq!(limit_change(95, 95), None);
    assert_eq!(
        profile_change(0, Some(1)).as_deref(),
        Some("Set the XMP memory profile: Off → Profile 1")
    );
    assert_eq!(mode_name(6), "Other setting (6)");
}

#[test]
fn off_is_warned_about_when_set_or_picked() {
    assert!(warns_off(0, Some(0)));
    assert!(warns_off(2, Some(0)));
    assert!(warns_off(0, Some(2)));
    assert!(!warns_off(2, Some(2)));
}

#[test]
fn the_limit_range_is_an_estimate_until_a_refusal_names_it() {
    let bounds = |current, max| {
        let range = TccRange::estimate(current, max);
        (range.min, range.max, range.estimated)
    };
    assert_eq!(bounds(100, 100), (85, 100, true));
    assert_eq!(bounds(70, 100), (70, 100, true));
    assert_eq!(bounds(10, 10), (1, 10, true));
    let known = TccRange::of(100, 100, Some((60, 100)));
    assert_eq!((known.min, known.estimated), (60, false));
}

fn offset(page: &Entity<Page>, cx: &mut VisualTestContext) -> Pixels {
    cx.run_until_parked();
    page.update(cx, |page, _| page.reveal.scroll.offset().y)
}

#[gpui_kit::test]
fn focus_on_the_last_card_controls_scrolls_to_them(cx: &mut TestAppContext) {
    let machine = Machine {
        crowded: true,
        ..Machine::new(boost(2, 2))
    };
    let (page, cx) = page(machine, cx);
    cx.simulate_resize(size(px(1024.), px(640.)));
    assert_eq!(offset(&page, cx), px(0.));

    // A key press makes the next focus change a keyboard one.
    cx.simulate_keystrokes("a");
    cx.update(|window, cx| {
        let menu = page.read(cx).overclocking.profile.as_ref();
        if let Some(menu) = menu {
            menu.state.focus_handle(cx).focus(window, cx);
        }
    });
    let at_menu = offset(&page, cx);
    cx.simulate_keystrokes("a");
    cx.update(|window, cx| window.focus_next(cx));
    let at_apply = offset(&page, cx);

    assert!(at_menu < px(0.), "the profile menu was scrolled into view");
    assert!(at_apply < at_menu, "and then its Apply button");
}

#[gpui_kit::test]
fn an_edited_limit_survives_a_change_of_range(cx: &mut TestAppContext) {
    let machine = Machine::new(boost(2, 2));
    let limit = machine.limit.clone();
    let (page, cx) = page(machine, cx);
    page.update_in(cx, |page, window, cx| {
        if let Some(field) = &page.overclocking.limit {
            field
                .field
                .update(cx, |field, cx| field.set_value(90, window, cx));
        }
        limit.store(80, Ordering::Relaxed);
        crate::service::send(Request::Refresh, cx);
    });
    cx.run_until_parked();

    page.update(cx, |page, cx| {
        let limit = page.overclocking.limit.as_ref();
        let seen = limit.map(|limit| (limit.range.min, limit.field.read(cx).value()));
        assert_eq!(seen, Some((80, 90)));
    });
}
