use std::sync::Arc;
use std::time::Duration;

use alien_backend::{BackendError, MockBackend, MockScenario};
use alien_core::AppSettings;
use alien_store::Store;
use gpui_kit::{App, Entity, Modifiers, TestAppContext, VisualTestContext, px, size};

use super::Page;
use super::availability::{FanSide, Hardware, LightSide, Need};
use super::catalog::{Control, Section, Shown};
use super::values::{Choice, Number, Toggle};
use super::view::row_id;
use crate::service::{self, Request};

/// The library, the theme and a service that saves nowhere unless given a store.
fn start(store: Option<Store>, scenario: MockScenario, cx: &mut App) {
    gpui_kit::init(cx);
    crate::theme::init(cx);
    crate::backend::init_with(Arc::new(MockBackend::new(scenario)), cx);
    service::init(store, cx);
}

/// Focuses the polling interval input, after typing `text`.
fn focus_polling_interval(
    page: &Entity<Page>,
    cx: &mut VisualTestContext,
    text: Option<&'static str>,
) {
    cx.update(|window, cx| {
        let input = page.read(cx).fields.input(Number::PollingInterval).clone();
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
    cx.update(|cx| start(None, scenario, cx));
    let (page, cx) = cx.add_window_view(Page::new);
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
    let administrator = [Need::Administrator, Need::Overclocking];
    let cases: [(S, &[Need]); 5] = [
        (S::Normal, &[]),
        (S::NoFanDevice, &[Need::Fans, Need::Overclocking]),
        (S::NoLightDevice, &[Need::Lights]),
        (S::NotAdministrator, &administrator),
        (
            S::Unavailable,
            &[
                Need::Fans,
                Need::Lights,
                Need::Administrator,
                Need::Overclocking,
            ],
        ),
    ];
    for (scenario, lost) in cases {
        let (_page, cx) = page(scenario, cx);
        cx.update(|_, cx| service::send(Request::ReadLighting, cx));
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(
                locked_rows(super::hardware(cx)),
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
        labels_needing(&[
            Need::Fans,
            Need::Lights,
            Need::Administrator,
            Need::Overclocking,
        ])
    );
}

#[test]
fn unsafe_lighting_is_its_own_state_without_a_retry() {
    let lights = LightSide::from_probe(Err(&BackendError::LightingUnavailable));
    let hardware = Hardware {
        fans: FanSide::Ready,
        lights,
        ..Hardware::default()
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
        fans: FanSide::from_probe(Err(&BackendError::Busy)),
        lights: LightSide::Ready,
        ..Hardware::default()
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
            Toggle::KeepRunning,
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
fn up_in_a_number_input_steps_the_saved_value(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    focus_polling_interval(&page, cx, None);

    cx.simulate_keystrokes("up");
    cx.run_until_parked();

    cx.update(|_, cx| {
        let interval = saved(cx).monitoring.polling_interval;
        assert_eq!(interval.milliseconds(), 6000);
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
fn the_interval_is_typed_in_seconds_and_stored_in_milliseconds() {
    let number = Number::PollingInterval;
    let read = |text| number.parse(text);
    assert_eq!(
        [read("0.1"), read("0,5"), read("5"), read("90")],
        [Some(500), Some(500), Some(5000), Some(60_000)]
    );
    assert_eq!([read("soon"), read("NaN")], [None, None]);
    let shown = [500, 1250, 5000, 60_000].map(|value| number.text(value));
    assert_eq!(shown, ["0.5", "1.25", "5", "60"]);
}

#[gpui_kit::test]
fn a_typed_polling_interval_is_stored_on_enter(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    focus_polling_interval(&page, cx, Some("1.5"));

    cx.simulate_keystrokes("enter");
    cx.run_until_parked();

    cx.update(|_, cx| {
        let interval = saved(cx).monitoring.polling_interval;
        assert_eq!(interval.milliseconds(), 1500);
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
    cx.update(|cx| start(None, MockScenario::Normal, cx));
    cx.update(|cx| {
        let mut settings = saved(cx);
        settings.monitoring.enabled = false;
        service::send(Request::ChangeSettings(Box::new(settings)), cx);
    });
    let (page, cx) = cx.add_window_view(Page::new);
    cx.run_until_parked();

    page.update(cx, |page, cx| {
        page.set_toggle(Toggle::Monitoring, true, cx);
    });

    cx.update(|_, cx| assert!(saved(cx).monitoring.enabled));
}

#[gpui_kit::test]
fn the_page_says_it_saves_by_itself_only_when_it_can(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    page.update(cx, |page, cx| assert_eq!(page.about_saving(cx), None));

    let folder = std::env::temp_dir().join(format!("alien-saves-{}", std::process::id()));
    cx.executor().allow_parking();
    cx.update(|_, cx| service::init(Some(Store::new(folder.clone())), cx));
    cx.run_until_parked();

    page.update(cx, |page, cx| assert!(page.about_saving(cx).is_some()));
    let _ = std::fs::remove_dir_all(folder);
}

#[gpui_kit::test]
fn a_file_that_cannot_be_used_blocks_changes(cx: &mut TestAppContext) {
    let folder = std::env::temp_dir().join(format!("alien-settings-{}", std::process::id()));
    assert!(std::fs::create_dir_all(&folder).is_ok());
    assert!(std::fs::write(folder.join("settings.json"), "not json").is_ok());
    cx.executor().allow_parking();
    cx.update(|cx| start(Some(Store::new(folder.clone())), MockScenario::Normal, cx));
    cx.run_until_parked();
    let (page, cx) = cx.add_window_view(Page::new);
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
        let input = page.read(cx).fields.input(Number::PollingInterval).clone();
        input.update(cx, |input, cx| input.set_value("7", window, cx));
        service::send(Request::Refresh, cx);
    });
    cx.run_until_parked();

    cx.update(|_, cx| {
        let input = page.read(cx).fields.input(Number::PollingInterval);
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
            "Keep running next to the clock when I close the window",
            "Read temperatures and fan speeds",
            "Update every",
            "Overclocking controls",
            "About this app",
            "Version",
            "License",
            "Homepage",
        ]
    );
}

#[gpui_kit::test]
fn seconds_with_a_point_can_be_typed(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    focus_polling_interval(&page, cx, Some(""));

    cx.simulate_input("2.5");
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();

    cx.update(|_, cx| {
        let interval = saved(cx).monitoring.polling_interval;
        assert_eq!(interval.milliseconds(), 2500);
    });
}

#[gpui_kit::test]
fn a_comma_typed_into_the_interval_is_not_dropped(cx: &mut TestAppContext) {
    for (typed, milliseconds) in [("2,5", 2500), ("1,000", 1000)] {
        let (page, cx) = page(MockScenario::Normal, cx);
        focus_polling_interval(&page, cx, Some(""));

        cx.simulate_input(typed);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();

        cx.update(|_, cx| {
            let interval = saved(cx).monitoring.polling_interval;
            assert_eq!(interval.milliseconds(), milliseconds, "{typed}");
        });
    }
}

fn fans_page(cx: &mut TestAppContext) -> &mut VisualTestContext {
    let (fans, cx) = cx.add_window_view(crate::pages::fans::Page::new);
    fans.update(cx, |fans, cx| fans.open_custom(cx));
    cx.run_until_parked();
    cx
}

#[gpui_kit::test]
fn the_switch_brings_the_overclocking_card_and_takes_it_away(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        crate::backend::init_with_writer(Arc::new(MockBackend::default()), cx);
        service::init(None, cx);
    });
    cx.run_until_parked();
    let (settings, _) = cx.add_window_view(Page::new);
    // Control is on before the switch is.
    cx.update(|cx| {
        service::single_copy_held(cx);
        service::send(Request::EnableControl, cx);
    });
    cx.run_until_parked();
    let toggle = |on: bool, cx: &mut TestAppContext| {
        settings.update(cx, |page, cx| {
            page.set_toggle(Toggle::Overclocking, on, cx);
        });
        cx.run_until_parked();
    };

    toggle(true, cx);
    let mut window = cx.clone();
    let fans = fans_page(&mut window);
    assert!(fans.debug_bounds("overclocking-card").is_some());
    assert!(fans.debug_bounds("enable-again").is_some());

    toggle(false, cx);
    fans.run_until_parked();
    assert!(fans.debug_bounds("overclocking-card").is_none());
}

#[gpui_kit::test]
fn the_homepage_address_is_copied_and_says_so_for_a_moment(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    let Some(button) = cx.debug_bounds("copy-link").map(|bounds| bounds.center()) else {
        panic!("no copy button");
    };

    cx.simulate_click(button, Modifiers::none());
    cx.run_until_parked();

    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(
        copied.as_deref(),
        Some("https://github.com/gmolinamendez/Alienware-Tools")
    );
    page.update(cx, |page, _| assert!(page.copied.is_some()));
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    page.update(cx, |page, _| assert!(page.copied.is_none()));
}

/// The switches, the number and the copy button, top to bottom.
#[gpui_kit::test]
fn tab_goes_down_the_page_and_keeps_each_stop_in_view(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    cx.simulate_resize(size(px(1024.), px(360.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    // A key press makes the focus changes keyboard ones.
    cx.simulate_keystrokes("a");

    let mut stops = Vec::new();
    for _ in 0..5 {
        page.update(cx, |page, _| page.reveal.focused_block.set(None));
        cx.update(|window, cx| window.focus_next(cx));
        cx.run_until_parked();
        // Draw again, at the position the page scrolled to.
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();

        let (block, view, offset) = page.update(cx, |page, _| {
            let reveal = &page.reveal;
            let scroll = &reveal.scroll;
            (reveal.focused_block.get(), scroll.bounds(), scroll.offset())
        });
        let Some(block) = block else {
            panic!("a stop outside every row, after {stops:?}");
        };
        assert!(
            block.top() >= view.top() - px(1.) && block.bottom() <= view.bottom() + px(1.),
            "{block:?} is outside {view:?}"
        );
        stops.push(block.top() - offset.y);
    }
    assert!(
        stops.windows(2).all(|pair| pair[0] < pair[1]),
        "not top to bottom: {stops:?}"
    );
}

#[test]
fn every_row_has_an_id_of_its_own_also_where_labels_repeat() {
    let ids: Vec<_> = Section::ALL
        .into_iter()
        .flat_map(|section| section.rows().iter().map(move |row| row_id(section, row)))
        .collect();
    let distinct: std::collections::HashSet<_> = ids.iter().collect();

    assert_eq!(distinct.len(), ids.len());
}

#[gpui_kit::test]
fn the_copy_button_explains_itself_on_hover(cx: &mut TestAppContext) {
    let (_page, cx) = page(MockScenario::Normal, cx);
    let Some(button) = cx.debug_bounds("copy-link").map(|bounds| bounds.center()) else {
        panic!("no copy button");
    };
    assert!(cx.debug_bounds("explanation").is_none());

    cx.simulate_mouse_move(button, None, Modifiers::none());
    cx.run_until_parked();
    cx.executor()
        .advance_clock(crate::components::explain::HOVER_DELAY);
    cx.run_until_parked();

    assert!(cx.debug_bounds("explanation").is_some());
}
