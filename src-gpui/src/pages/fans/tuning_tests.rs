//! The Processor and Overclocking cards.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

use alien_backend::{
    BackendError, Command, MockBackend, PlanBoost, PlanWrite, ReadBackend, ThermalWriter, Written,
};
use alien_core::{
    BoostChange, BoostRecord, Capabilities, CpuBoost, LightingInventory, TccReading,
    TemperatureReading, ThermalSnapshot, XmpProfile,
};
use alien_store::Store;
use gpui_kit::component::IndexPath;
use gpui_kit::{
    App, AppContext as _, Entity, Focusable as _, KeyUpEvent, Keystroke, Pixels, TestAppContext,
    VisualTestContext, px, size,
};

use super::Page;
use super::apply::write_line;
use super::overclocking::{
    Entry, limit_change, limit_lines, profile_change, profile_lines, typed_limit,
};
use super::processor::{boost_change, boost_request, mode_name, warns_off};
use crate::control_ui::written;
use crate::service::{self, Request, Setting, WriteOutcome};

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
    });
    cx.update(|_, cx| {
        let service = service::state(cx);
        let boost = service.read(cx).control().cpu_boost();
        assert!(boost.is_some_and(Result::is_err));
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
            limit.set(90, window, cx);
        }
        crate::service::send(Request::Refresh, cx);
    });
    cx.run_until_parked();

    assert_eq!(picked(&page, cx), [Some(0), None]);
    page.update(cx, |page, cx| {
        assert_eq!(entered(page, cx), Some((false, Some(90))));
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
        limit_change(95, Some(90)).as_deref(),
        Some("Set the CPU temperature limit: 95 → 90 °C")
    );
    assert_eq!(limit_change(95, Some(95)), None);
    assert_eq!(limit_change(95, None), None);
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

/// Whether the field is a slider, and the value it would send.
fn entered(page: &Page, cx: &mut gpui_kit::Context<Page>) -> Option<(bool, Option<u8>)> {
    let limit = page.overclocking.limit.as_ref()?;
    Some((matches!(limit.entry, Entry::Slider(_)), limit.picked(cx)))
}

#[test]
fn a_typed_limit_is_not_above_the_highest_and_no_lowest_is_made_up() {
    assert_eq!(typed_limit(" 40 ", 100), Some(40));
    assert_eq!(typed_limit("100", 100), Some(100));
    assert_eq!(typed_limit("101", 100), None);
    assert_eq!(typed_limit("0", 100), None);
    assert_eq!(typed_limit("warm", 100), None);
}

#[test]
fn a_boost_write_needs_a_mode_for_both_supplies() {
    assert!(boost_request([Some(0), Some(2)]).is_some());
    assert_eq!(boost_request([Some(0), None]), None);
    assert_eq!(boost_request([None, Some(2)]), None);
}

#[test]
fn a_confirmation_says_what_stays_and_how_to_go_back() {
    let limit = limit_lines("change".into(), 100).join(" ");
    assert!(limit.contains("stays after control is turned off"));
    assert!(limit.contains("set 100 °C"));

    let profile = profile_lines("change".into(), 0).join(" ");
    assert!(profile.contains("stays after control is turned off"));
    assert!(profile.contains("choose Off"));
    assert!(profile.contains("stop the computer from starting"));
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

/// Lets the field follow a range a refusal has named, and reads it before
/// the page draws again with the range the service has.
fn name_range(
    page: &Entity<Page>,
    range: (u8, u8),
    cx: &mut VisualTestContext,
) -> Option<(bool, Option<u8>)> {
    page.update_in(cx, |page, window, cx| {
        if let Some(limit) = &mut page.overclocking.limit {
            limit.follow(100, 100, Some(range), window, cx);
        }
        entered(page, cx)
    })
}

#[gpui_kit::test]
fn the_limit_is_a_number_until_the_range_is_named(cx: &mut TestAppContext) {
    let (page, cx) = page(Machine::new(boost(2, 2)), cx);
    page.update_in(cx, |page, window, cx| {
        assert_eq!(entered(page, cx), Some((false, Some(100))));
        if let Some(limit) = &page.overclocking.limit {
            limit.set(90, window, cx);
        }
    });

    // What was entered is kept where it fits.
    let seen = name_range(&page, (60, 100), cx);
    assert_eq!(seen, Some((true, Some(90))));
}

#[gpui_kit::test]
fn a_refused_low_value_is_not_turned_into_the_lowest(cx: &mut TestAppContext) {
    let (page, cx) = page(Machine::new(boost(2, 2)), cx);
    page.update_in(cx, |page, window, cx| {
        if let Some(limit) = &page.overclocking.limit {
            limit.set(20, window, cx);
        }
    });

    let seen = name_range(&page, (60, 100), cx);
    assert_eq!(seen, Some((true, Some(100))));
}

#[gpui_kit::test]
fn the_card_is_there_only_with_the_setting_on(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
        crate::service::init(None, cx);
    });
    let (page, cx) = cx.add_window_view(Page::new);
    page.update(cx, |page, cx| {
        page.custom_open = true;
        cx.notify();
    });
    cx.run_until_parked();
    page.read_with(cx, |page, _| assert!(page.overclocking.limit.is_none()));

    cx.update(|_, cx| allow_overclocking(cx));
    cx.run_until_parked();

    page.read_with(cx, |page, _| assert!(page.overclocking.limit.is_some()));
}

#[gpui_kit::test]
fn a_refused_profile_says_why_beside_it(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
        service::init(None, cx);
        service::single_copy_held(cx);
        service::send(Request::EnableControl, cx);
    });
    cx.run_until_parked();

    // The setting was off when control was turned on.
    cx.update(|cx| {
        allow_overclocking(cx);
        let profile = XmpProfile::new(1).unwrap_or_else(|| panic!("no profile 1"));
        service::send(Request::ApplyXmp { profile }, cx);
    });
    cx.run_until_parked();

    cx.update(|cx| {
        assert!(write_line(Setting::Xmp, cx).is_some());
        assert!(write_line(Setting::Tcc, cx).is_none());
        let service = service::state(cx);
        let write = service.read(cx).control().last_write_of(Setting::Xmp);
        let said = write.map(written).unwrap_or_default();
        assert!(said.contains("Turn control off and on again"), "{said}");
    });
}

fn press(keys: &'static str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    // A focused button clicks on key up, so each press needs both halves.
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        if let Ok(keystroke) = Keystroke::parse(key) {
            cx.simulate_event(KeyUpEvent { keystroke });
        }
    }
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_confirmed_value_is_written_and_the_old_one_is_offered(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
        service::init(None, cx);
        allow_overclocking(cx);
    });
    let mut page = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Page::new(window, cx));
        page = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let Some(page) = page else {
        panic!("no page");
    };
    cx.update(|_, cx| {
        service::single_copy_held(cx);
        service::send(Request::EnableControl, cx);
    });
    page.update(cx, |page, cx| {
        page.custom_open = true;
        cx.notify();
    });
    cx.run_until_parked();
    page.update_in(cx, |page, window, cx| {
        if let Some(limit) = &page.overclocking.limit {
            limit.set(90, window, cx);
            if let Entry::Typed(input) = &limit.entry {
                input.focus_handle(cx).focus(window, cx);
            }
        }
    });

    // To the Apply button, open the question, then its confirm button.
    press("end", cx);
    cx.update(|window, cx| window.focus_next(cx));
    press("enter", cx);
    press("tab enter", cx);

    cx.update(|_, cx| {
        let service = service::state(cx);
        let service = service.read(cx);
        let write = service.control().last_write_of(Setting::Tcc);
        assert!(write.is_some_and(|write| matches!(write.outcome, WriteOutcome::Confirmed)));
    });
    page.read_with(cx, |page, _| {
        assert_eq!(page.overclocking.limit_before.get(), Some(100));
    });
    assert!(cx.debug_bounds("limit-back").is_some());
}

/// The mock, which refuses every temperature limit and names its range.
#[derive(Default)]
struct Strict(MockBackend);

impl ReadBackend for Strict {
    fn capabilities(&self) -> Result<Capabilities, BackendError> {
        self.0.capabilities()
    }

    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.0.thermal_snapshot()
    }

    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError> {
        self.0.lighting_inventory()
    }

    fn cpu_boost(&self) -> Result<CpuBoost, BackendError> {
        self.0.cpu_boost()
    }
}

impl ThermalWriter for Strict {
    fn write(&self, _: &Command) -> Result<Written, BackendError> {
        Err(BackendError::TccOutOfRange { min: 80, max: 100 })
    }

    fn plan_boost(&self, plan: Option<&str>) -> Result<PlanBoost, BackendError> {
        self.0.plan_boost(plan)
    }

    fn write_plan(&self, write: &PlanWrite) -> Result<(), BackendError> {
        self.0.write_plan(write)
    }

    fn settled_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.0.settled_snapshot()
    }

    fn loop_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.0.loop_snapshot()
    }

    fn max_read_time(&self) -> Duration {
        self.0.max_read_time()
    }

    fn g_mode_return_index(&self) -> u8 {
        self.0.g_mode_return_index()
    }
}

#[gpui_kit::test]
fn a_refused_limit_turns_the_field_into_a_slider(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init_with_writer(Arc::new(Strict::default()), cx);
        service::init(None, cx);
        allow_overclocking(cx);
    });
    let (page, cx) = cx.add_window_view(Page::new);
    cx.update(|_, cx| {
        service::single_copy_held(cx);
        service::send(Request::EnableControl, cx);
    });
    page.update(cx, |page, cx| {
        page.custom_open = true;
        cx.notify();
    });
    cx.run_until_parked();

    cx.update(|_, cx| service::send(Request::ApplyTcc { celsius: 20 }, cx));
    cx.run_until_parked();

    page.update(cx, |page, cx| {
        // The limit that was there is still the one in the field.
        assert_eq!(entered(page, cx), Some((true, Some(100))));
    });
}

#[gpui_kit::test]
fn the_arrow_keys_change_what_apply_would_send(cx: &mut TestAppContext) {
    let (page, cx) = page(Machine::new(boost(2, 2)), cx);
    page.update_in(cx, |page, window, cx| {
        if let Some(limit) = &page.overclocking.limit
            && let Entry::Typed(input) = &limit.entry
        {
            input.focus_handle(cx).focus(window, cx);
        }
    });

    press("down down up", cx);

    page.update(cx, |page, cx| {
        assert_eq!(entered(page, cx), Some((false, Some(99))));
    });
}

#[gpui_kit::test]
fn a_mode_left_by_a_crash_is_said_and_put_back(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("alien-crash-{}", std::process::id()));
    let store = Store::new(&folder);
    // The mock holds 2: an earlier run wrote it over 0 and never put it back.
    let left = BoostChange {
        original: 0,
        written: BTreeSet::from([2]),
    };
    let record = BoostRecord::from([("mock".to_owned(), [Some(left), None])]);
    assert!(store.save_boost_record(&record).is_ok());
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init(cx);
        service::init(Some(store.clone()), cx);
    });
    cx.run_until_parked();
    let (page, cx) = cx.add_window_view(Page::new);
    page.update(cx, |page, cx| {
        page.custom_open = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("boost-unrestored").is_some());

    cx.update(|_, cx| {
        service::single_copy_held(cx);
        service::send(Request::EnableControl, cx);
    });
    cx.run_until_parked();
    cx.update(|_, cx| service::send(Request::RestoreCpuBoost, cx));
    cx.run_until_parked();

    let now = cx.update(|_, cx| {
        let service = service::state(cx);
        let control = service.read(cx).control();
        control
            .cpu_boost()
            .and_then(|read| read.as_ref().ok().copied())
    });
    assert_eq!(now.map(|boost| boost.plugged_in), Some(0));
    assert_eq!(store.load_boost_record(), None);
    assert!(cx.debug_bounds("boost-unrestored").is_none());
    // A leftover temporary folder is harmless.
    let _ = std::fs::remove_dir_all(&folder);
}
