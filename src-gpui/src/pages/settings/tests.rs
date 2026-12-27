use std::sync::Arc;

use alien_backend::{BackendError, MockBackend, MockScenario};
use alien_core::AppSettings;
use alien_store::Store;
use gpui_kit::{App, Entity, TestAppContext, VisualTestContext};

use super::Page;
use super::availability::{FanSide, Hardware, LightSide, Need};
use super::catalog::{Control, Section, Shown};
use super::values::{Choice, Number, Toggle};
use crate::service::{self, Request};

/// The library, the theme and a service that saves nowhere unless given a store.
fn start(store: Option<Store>, cx: &mut App) {
    gpui_kit::init(cx);
    crate::theme::init(cx);
    crate::backend::init(cx);
    service::init(store, cx);
}

/// Opens the advanced part and focuses the input in it, after typing `text`.
fn focus_polling_interval(
    page: &Entity<Page>,
    cx: &mut VisualTestContext,
    text: Option<&'static str>,
) {
    page.update(cx, |page, cx| {
        page.show(Section::Monitoring, cx);
        page.advanced_open = true;
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        let input = page
            .read(cx)
            .fields
            .input(Number::PollingMilliseconds)
            .clone();
        input.update(cx, |input, cx| {
            if let Some(text) = text {
                input.set_value(text, window, cx);
            }
            input.focus(window, cx);
        });
    });
    cx.run_until_parked();
}

fn saved(cx: &App) -> AppSettings {
    super::settings(cx).clone()
}

fn page(scenario: MockScenario, cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| start(None, cx));
    let backend = Arc::new(MockBackend::new(scenario));
    let (page, cx) = cx.add_window_view(move |window, cx| Page::with_backend(backend, window, cx));
    cx.run_until_parked();
    (page, cx)
}

/// The labels of the rows that cannot be changed, apart from the one that is
/// locked on every machine.
fn locked_rows(hardware: Hardware) -> Vec<&'static str> {
    Section::ALL
        .iter()
        .flat_map(|section| section.rows())
        .filter(|row| !matches!(row.need, Need::Locked(_)))
        .filter(|row| hardware.lock_reason(row.need).is_some())
        .map(|row| row.label)
        .collect()
}

fn labels_needing(needs: &[Need]) -> Vec<&'static str> {
    Section::ALL
        .iter()
        .flat_map(|section| section.rows())
        .filter(|row| needs.contains(&row.need))
        .map(|row| row.label)
        .collect()
}

#[gpui_kit::test]
fn each_scenario_locks_the_rows_it_takes_away(cx: &mut TestAppContext) {
    use MockScenario as S;
    let administrator = [Need::Administrator];
    let cases: [(S, &[Need]); 5] = [
        (S::Normal, &[]),
        (S::NoFanDevice, &[Need::Fans]),
        (S::NoLightDevice, &[Need::Lights]),
        (S::NotAdministrator, &administrator),
        (
            S::Unavailable,
            &[Need::Fans, Need::Lights, Need::Administrator],
        ),
    ];
    cx.update(|cx| start(None, cx));
    for (scenario, lost) in cases {
        let backend = Arc::new(MockBackend::new(scenario));
        let (page, cx) =
            cx.add_window_view(move |window, cx| Page::with_backend(backend, window, cx));
        cx.run_until_parked();
        page.update(cx, |page, _| {
            assert_eq!(
                locked_rows(page.hardware),
                labels_needing(lost),
                "{scenario:?}"
            );
        });
    }
}

#[test]
fn every_row_that_needs_hardware_is_locked_while_checking() {
    assert_eq!(
        locked_rows(Hardware::default()),
        labels_needing(&[Need::Fans, Need::Lights, Need::Administrator])
    );
}

#[test]
fn unsafe_lighting_is_its_own_state_without_a_retry() {
    let lights = LightSide::from_probe(Err(BackendError::LightingUnavailable));
    let hardware = Hardware {
        fans: FanSide::Ready,
        lights,
    };

    assert_eq!(lights, LightSide::Unsafe);
    assert!(
        hardware
            .lock_reason(Need::Lights)
            .is_some_and(|reason| reason.contains("without risking a change"))
    );
    assert!(!hardware.read_failed(Need::Lights));
}

#[test]
fn a_failed_read_locks_its_rows_and_offers_a_retry() {
    let hardware = Hardware {
        fans: FanSide::from_probe(Err(BackendError::Busy)),
        lights: LightSide::Ready,
    };

    assert!(hardware.lock_reason(Need::Fans).is_some());
    assert!(hardware.read_failed(Need::Fans));
    assert!(!hardware.read_failed(Need::Lights));
}

#[test]
fn nothing_is_on_that_the_design_has_off() {
    let settings = AppSettings::default();
    let on: Vec<Toggle> = Section::ALL
        .iter()
        .flat_map(|section| section.rows())
        .filter_map(|row| match row.control {
            Control::Switch(toggle) => Some(toggle),
            _ => None,
        })
        .filter(|toggle| toggle.get(&settings))
        .collect();

    assert_eq!(
        on,
        [
            Toggle::CheckForUpdates,
            Toggle::CapsLockBlink,
            Toggle::Monitoring,
            Toggle::DiskSensors,
            Toggle::RestorePowerMode,
            Toggle::LightsOn,
            Toggle::KeepPowerLights,
            Toggle::GammaCorrection,
            Toggle::SoftwareEffects,
            Toggle::GlobalHotkeys,
        ]
    );
    assert_eq!(settings.monitoring.polling_interval.milliseconds(), 5000);
    assert_eq!(settings.lighting.dim_level, 164);
}

#[gpui_kit::test]
fn a_locked_switch_changes_nothing(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::NoFanDevice, cx);

    page.update(cx, |page, cx| {
        page.set_toggle(Toggle::Overclocking, true, cx);
        page.set_toggle(Toggle::ForcedControl, true, cx);
        page.set_toggle(Toggle::StartMinimised, true, cx);
    });

    cx.update(|_, cx| {
        let settings = saved(cx);
        assert!(!settings.cooling.overclocking_controls);
        assert!(!settings.cooling.forced_control);
        assert!(settings.application.start_minimised);
    });
}

#[test]
fn typed_numbers_stay_in_range() {
    assert_eq!(Number::DimLevel.parse("300"), Some(255));
    assert_eq!(Number::DimLevel.parse("-4"), Some(0));
    assert_eq!(Number::OffAfterSeconds.parse("0"), Some(1));
    assert_eq!(Number::DimLevel.parse("bright"), None);
}

#[gpui_kit::test]
fn arrows_move_through_the_sections_and_stop_at_the_ends(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    cx.update(|window, cx| {
        page.update(cx, |page, cx| page.step_section(0, window, cx));
    });
    cx.run_until_parked();

    cx.simulate_keystrokes("up down down");

    // Only Monitoring and About have rows to show, so two presses reach the end.
    page.update(cx, |page, _| assert_eq!(page.section, Section::About));
}

#[gpui_kit::test]
fn up_in_a_number_input_steps_the_saved_value(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    focus_polling_interval(&page, cx, None);

    cx.simulate_keystrokes("up");
    cx.run_until_parked();

    cx.update(|_, cx| {
        let interval = saved(cx).monitoring.polling_interval;
        assert_eq!(interval.milliseconds(), 5001);
    });
}

#[test]
fn a_picked_refresh_rate_is_stored() {
    let mut settings = AppSettings::default();
    Choice::BatteryRefreshRate.select(1, &mut settings);

    let rate = settings.battery.refresh_rate;
    assert_eq!(rate.map(alien_core::RefreshRate::hertz), Some(60));
    assert_eq!(Choice::BatteryRefreshRate.selected(&settings), Some(1));
}

#[test]
fn the_polling_interval_stays_between_half_a_second_and_a_minute() {
    assert_eq!(Number::PollingMilliseconds.parse("100"), Some(500));
    assert_eq!(Number::PollingMilliseconds.parse("1000"), Some(1000));
    assert_eq!(Number::PollingMilliseconds.parse("90000"), Some(60_000));
}

#[gpui_kit::test]
fn a_typed_polling_interval_is_stored_on_enter(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    focus_polling_interval(&page, cx, Some("1000"));

    cx.simulate_keystrokes("enter");
    cx.run_until_parked();

    cx.update(|_, cx| {
        let interval = saved(cx).monitoring.polling_interval;
        assert_eq!(interval.milliseconds(), 1000);
    });
}

#[test]
fn every_row_has_a_help_text() {
    for row in Section::ALL.iter().flat_map(|section| section.rows()) {
        assert!(!row.help.is_empty(), "{}", row.label);
    }
}

#[gpui_kit::test]
fn a_change_keeps_the_settings_that_are_not_shown(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);

    page.update(cx, |page, cx| {
        page.set_toggle(Toggle::StartWithWindows, true, cx);
        page.set_toggle(Toggle::Monitoring, false, cx);
    });

    cx.update(|_, cx| {
        let settings = saved(cx);
        assert!(settings.application.start_with_windows);
        assert!(!settings.monitoring.enabled);
    });
}

#[gpui_kit::test]
fn monitoring_that_is_off_can_be_turned_on_again(cx: &mut TestAppContext) {
    cx.update(|cx| start(None, cx));
    cx.update(|cx| {
        let mut settings = saved(cx);
        settings.monitoring.enabled = false;
        service::send(Request::ChangeSettings(Box::new(settings)), cx);
    });
    let backend = Arc::new(MockBackend::new(MockScenario::Normal));
    let (page, cx) = cx.add_window_view(move |window, cx| Page::with_backend(backend, window, cx));
    cx.run_until_parked();

    page.update(cx, |page, cx| {
        page.set_toggle(Toggle::Monitoring, true, cx);
    });

    cx.update(|_, cx| assert!(saved(cx).monitoring.enabled));
}

#[gpui_kit::test]
fn a_file_that_cannot_be_used_blocks_changes(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("alien-settings-{}", std::process::id()));
    assert!(std::fs::create_dir_all(&folder).is_ok());
    assert!(std::fs::write(folder.join("settings.json"), "not json").is_ok());
    cx.executor().allow_parking();
    cx.update(|cx| start(Some(Store::new(folder.clone())), cx));
    cx.run_until_parked();
    let backend = Arc::new(MockBackend::new(MockScenario::Normal));
    let (page, cx) = cx.add_window_view(move |window, cx| Page::with_backend(backend, window, cx));
    cx.run_until_parked();

    cx.update(|_, cx| assert!(super::unavailable(cx).is_some()));
    page.update(cx, |page, cx| {
        page.set_toggle(Toggle::Monitoring, false, cx);
    });

    cx.update(|_, cx| assert!(saved(cx).monitoring.enabled));
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui_kit::test]
fn a_notification_does_not_wipe_half_typed_text(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    cx.update(|window, cx| {
        page.update(cx, |page, cx| page.show(Section::Monitoring, cx));
        let input = page
            .read(cx)
            .fields
            .input(Number::PollingMilliseconds)
            .clone();
        input.update(cx, |input, cx| input.set_value("7", window, cx));
        service::send(Request::Refresh, cx);
    });
    cx.run_until_parked();

    cx.update(|_, cx| {
        let input = page.read(cx).fields.input(Number::PollingMilliseconds);
        assert_eq!(input.read(cx).value().as_ref(), "7");
    });
}

#[test]
fn only_rows_with_an_effect_are_listed() {
    let listed: Vec<_> = Section::listed()
        .flat_map(|section| section.rows())
        .filter(|row| row.shown != Shown::NotYet)
        .map(|row| row.label)
        .collect();

    assert_eq!(
        listed,
        [
            "Enable fan control and monitoring",
            "Polling interval",
            "Version",
            "License",
            "Homepage",
        ]
    );
}
