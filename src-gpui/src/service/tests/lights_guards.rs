//! What takes a light confirmation away, or never gives one.

use alien_backend::MockBackend;
use alien_core::{AppConfig, LightingInventory};

use super::config::passes;
use super::control::ask;
use super::lights::{confirm, light_up, phase, said, set};
use super::*;
use crate::service::{LeftOutWhy, LightPhase};

const CHANGED: &str = "Nothing was sent: the lights changed, look again and confirm once more.";

fn changes(cx: &mut TestAppContext) -> Option<usize> {
    cx.update(|cx| state(cx).read(cx).light_plan().map(|plan| plan.changes()))
}

fn monitoring_off(cx: &mut TestAppContext) {
    let mut config = AppConfig::default();
    config.settings.monitoring.enabled = false;
    cx.update(|cx| change_settings(&config, cx));
    cx.run_until_parked();
}

fn assert_dropped(backend: &MockBackend, cx: &mut TestAppContext) {
    ask(set(100), cx);
    assert_eq!(phase(cx), LightPhase::Off);
    assert_eq!(backend.light_writes(), []);
}

#[gpui_kit::test]
fn monitoring_off_drops_the_confirmation_with_control_on(cx: &mut TestAppContext) {
    let backend = light_up(MockBackend::default(), cx);
    ask(Request::EnableControl, cx);
    confirm(cx);

    monitoring_off(cx);

    assert_dropped(&backend, cx);
}

#[gpui_kit::test]
fn monitoring_off_drops_the_confirmation_with_control_off(cx: &mut TestAppContext) {
    let backend = light_up(MockBackend::default(), cx);
    confirm(cx);

    monitoring_off(cx);

    assert_dropped(&backend, cx);
}

#[gpui_kit::test]
fn closing_that_turns_control_off_drops_the_confirmation(cx: &mut TestAppContext) {
    let backend = light_up(MockBackend::default(), cx);
    ask(Request::EnableControl, cx);
    confirm(cx);

    let window = cx.add_empty_window();
    window.update(|window, cx| {
        state(cx).update(cx, |service, cx| service.should_close(window, cx));
    });
    window.run_until_parked();

    assert_dropped(&backend, cx);
}

/// Lights that differ from the ones the question was asked about.
fn one_more_light() -> Result<LightingInventory, BoxError> {
    let mut inventory = MockBackend::default().lighting_inventory()?;
    let mut light = inventory.devices[0].lights[0].clone();
    light.id = 2;
    inventory.devices[0].lights.push(light);
    Ok(inventory)
}

#[gpui_kit::test]
fn lights_other_than_the_ones_shown_are_not_switched_on(cx: &mut TestAppContext) {
    passes(other_lights_case(cx));
}

fn other_lights_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = light_up(MockBackend::default(), cx);
    backend.replace_lights(one_more_light()?);

    confirm(cx);

    assert_eq!(said(cx), CHANGED);
    assert_eq!(changes(cx), Some(2), "the new ones are shown");
    assert_dropped(&backend, cx);
    confirm(cx);
    assert_eq!(phase(cx), LightPhase::On);
    Ok(())
}

#[gpui_kit::test]
fn an_unflagged_power_button_could_be_any_light(cx: &mut TestAppContext) {
    passes(unflagged_case(cx));
}

fn unflagged_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let mut inventory = MockBackend::default().lighting_inventory()?;
    for light in &mut inventory.devices[0].lights {
        light.power_button = false;
    }
    let backend = light_up(MockBackend::with_lights(inventory), cx);
    let plan = cx.update(|cx| state(cx).read(cx).light_plan());
    let whys: Vec<_> = plan
        .iter()
        .flat_map(|p| &p.left_out)
        .map(|l| l.why)
        .collect();
    assert_eq!(whys, [LeftOutWhy::Unsure, LeftOutWhy::Unsure]);
    confirm(cx);

    ask(set(100), cx);

    assert_eq!(backend.light_writes(), []);
    assert_eq!(
        said(cx),
        "Nothing was sent: the app is not sure what these lights are."
    );
    Ok(())
}

#[gpui_kit::test]
fn a_run_that_cannot_change_lights_says_so(cx: &mut TestAppContext) {
    cx.update(|cx| {
        crate::backend::init_with(Arc::new(MockBackend::default()), cx);
        crate::service::init(None, cx);
    });

    let why = cx.update(|cx| {
        state(cx)
            .read(cx)
            .light_plan()
            .and_then(|plan| plan.refusal())
    });

    assert_eq!(why, Some("this run of the app cannot change lights"));
}
