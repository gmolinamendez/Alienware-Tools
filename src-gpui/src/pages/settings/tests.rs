use std::sync::Arc;

use alien_backend::{BackendError, MockBackend, MockScenario};
use gpui_kit::{Entity, Focusable as _, KeyUpEvent, Keystroke, TestAppContext, VisualTestContext};

use super::Page;
use super::availability::{FanSide, Hardware, LightSide, Need};
use super::catalog::{Control, Section};
use super::draft::{Choice, Draft, Number, Toggle};

fn page(scenario: MockScenario, cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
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
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
    });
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
    let mut draft = Draft::default();
    let on: Vec<Toggle> = Section::ALL
        .iter()
        .flat_map(|section| section.rows())
        .filter_map(|row| match row.control {
            Control::Switch(toggle) => Some(toggle),
            _ => None,
        })
        .filter(|toggle| *toggle.value_mut(&mut draft))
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
    assert_eq!(draft.monitoring.polling_milliseconds, 5000);
    assert_eq!(draft.lighting.dim_level, 164);
}

#[gpui_kit::test]
fn a_locked_switch_changes_nothing(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::NoFanDevice, cx);

    page.update(cx, |page, cx| {
        page.set_toggle(Toggle::Overclocking, true, cx);
        page.set_toggle(Toggle::ForcedControl, true, cx);
        page.set_toggle(Toggle::StartMinimised, true, cx);

        assert!(!page.draft.cooling.overclocking_controls);
        assert!(!page.draft.cooling.forced_control);
        assert!(page.draft.application.start_minimised);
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

    page.update(cx, |page, _| assert_eq!(page.section, Section::Cooling));
}

#[gpui_kit::test]
fn up_in_the_dim_level_input_steps_the_draft(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    cx.update(|window, cx| {
        page.update(cx, |page, cx| page.show(Section::Lighting, cx));
        let input = page.read(cx).fields.input(Number::DimLevel).clone();
        input.update(cx, |input, cx| input.focus(window, cx));
    });
    cx.run_until_parked();

    cx.simulate_keystrokes("up");
    cx.run_until_parked();

    page.update(cx, |page, _| assert_eq!(page.draft.lighting.dim_level, 165));
}

#[gpui_kit::test]
fn picking_a_refresh_rate_changes_the_draft(cx: &mut TestAppContext) {
    let (page, cx) = page(MockScenario::Normal, cx);
    cx.update(|window, cx| {
        page.update(cx, |page, cx| page.show(Section::Battery, cx));
        let select = page
            .read(cx)
            .fields
            .select(Choice::BatteryRefreshRate)
            .clone();
        select.focus_handle(cx).focus(window, cx);
    });
    cx.run_until_parked();

    // Open, move one row down from "Keep" and confirm.
    for key in ["enter", "down", "enter"] {
        cx.simulate_keystrokes(key);
        let Ok(keystroke) = Keystroke::parse(key) else {
            panic!("{key} is not a keystroke");
        };
        cx.simulate_event(KeyUpEvent { keystroke });
        cx.run_until_parked();
    }

    page.update(cx, |page, _| {
        assert_eq!(page.draft.battery.refresh_rate, Some(60));
    });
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
    cx.update(|window, cx| {
        page.update(cx, |page, cx| page.show(Section::Monitoring, cx));
        let input = page
            .read(cx)
            .fields
            .input(Number::PollingMilliseconds)
            .clone();
        input.update(cx, |input, cx| {
            input.set_value("1000", window, cx);
            input.focus(window, cx);
        });
    });
    cx.run_until_parked();

    cx.simulate_keystrokes("enter");
    cx.run_until_parked();

    page.update(cx, |page, _| {
        assert_eq!(page.draft.monitoring.polling_milliseconds, 1000);
    });
}

#[test]
fn every_row_has_a_help_text() {
    for row in Section::ALL.iter().flat_map(|section| section.rows()) {
        assert!(!row.help.is_empty(), "{}", row.label);
    }
}
