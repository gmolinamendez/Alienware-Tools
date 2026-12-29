//! Changing the lights, against the mock.

use std::sync::Arc;

use alien_backend::{MockBackend, SentLights};
use alien_core::{
    AppConfig, CoolingChoice, Effect, EffectAction, EffectChain, EffectLength, EffectSpeed,
    FanSettings, LightAddress, LightSetting, LightingInventory, Profile, ProfileLights, Profiles,
    Rgb,
};

use super::config::passes;
use super::control::{ask, sleep};
use super::*;
use crate::service::{LeftOutWhy, LightPhase, LightResult};

const RED: Rgb = Rgb {
    red: 255,
    green: 0,
    blue: 0,
};

pub(super) fn light_up(mock: MockBackend, cx: &mut TestAppContext) -> Arc<MockBackend> {
    let backend = Arc::new(mock);
    let shared = backend.clone();
    cx.update(|cx| {
        crate::backend::init_with_writer(shared.clone(), cx);
        crate::backend::set_light_writer(shared, cx);
        crate::service::init(None, cx);
        crate::service::single_copy_held(cx);
    });
    cx.run_until_parked();
    ask(Request::ReadLighting, cx);
    backend
}

pub(super) fn confirm(cx: &mut TestAppContext) {
    ask(Request::EnableLightWrites, cx);
}

pub(super) fn set(brightness: u8) -> Request {
    Request::SetLights {
        colour: RED,
        brightness,
    }
}

pub(super) fn phase(cx: &mut TestAppContext) -> LightPhase {
    cx.update(|cx| state(cx).read(cx).light_phase())
}

pub(super) fn result(cx: &mut TestAppContext) -> Option<LightResult> {
    cx.update(|cx| state(cx).read(cx).light_result().cloned())
}

pub(super) fn said(cx: &mut TestAppContext) -> String {
    result(cx).map_or_else(String::new, |result| result.message())
}

pub(super) fn red_to_the_rear_ring(red: u8) -> SentLights {
    SentLights {
        lights: vec![(0, 0)],
        colour: Some(Rgb { red, ..RED }),
    }
}

/// The mock's usual lights, changed for one test.
pub(super) fn lights(change: impl FnOnce(&mut LightingInventory)) -> Result<MockBackend, BoxError> {
    let mut inventory = MockBackend::default().lighting_inventory()?;
    change(&mut inventory);
    Ok(MockBackend::with_lights(inventory))
}

#[gpui_kit::test]
fn nothing_is_sent_without_a_confirmation(cx: &mut TestAppContext) {
    let backend = light_up(MockBackend::default(), cx);

    ask(set(100), cx);

    assert_eq!(backend.light_writes(), []);
    assert_eq!(phase(cx), LightPhase::Off);
}

/// A saved profile with a light colour, and a cooling choice.
fn profile_with_lights() -> Result<AppConfig, BoxError> {
    let inventory = MockBackend::default().lighting_inventory()?;
    let light = LightAddress {
        device: inventory.devices[0].id(),
        light: 0,
    };
    let chain = EffectChain::new(vec![EffectAction {
        effect: Effect::Color,
        colour: RED,
        speed: EffectSpeed(0),
        length: EffectLength(0),
    }])?;
    let mut work = Profile::new("Work");
    work.lights = ProfileLights::new(&inventory, vec![LightSetting { light, chain }])?;
    work.fans = Some(FanSettings::default().with_cooling(Some(CoolingChoice::Quiet)));
    let mut config = AppConfig::default();
    let mut list = config.profiles.list().to_vec();
    list.push(work);
    config.profiles = Profiles::new(list, config.profiles.default_name().to_owned())?;
    Ok(config)
}

#[gpui_kit::test]
fn loading_and_using_a_profile_with_lights_sends_nothing(cx: &mut TestAppContext) {
    passes(profile_case(cx));
}

fn profile_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let folder = Folder::new()?;
    folder.store().save(&profile_with_lights()?)?;
    let backend = Arc::new(MockBackend::default());
    let shared = backend.clone();
    cx.update(|cx| {
        crate::backend::init_with_writer(shared.clone(), cx);
        crate::backend::set_light_writer(shared, cx);
        crate::service::init(Some(folder.store()), cx);
        crate::service::single_copy_held(cx);
    });
    cx.run_until_parked();
    assert_eq!(backend.light_writes(), [], "at startup");

    ask(Request::EnableControl, cx);
    ask(Request::ReadLighting, cx);
    confirm(cx);
    let name = "Work".into();
    ask(Request::ApplyProfile { name }, cx);

    assert_eq!(phase(cx), LightPhase::On);
    assert_eq!(backend.light_writes(), []);
    Ok(())
}

#[gpui_kit::test]
fn a_confirmed_colour_is_scaled_and_leaves_the_power_button(cx: &mut TestAppContext) {
    let backend = light_up(MockBackend::default(), cx);
    let plan = cx.update(|cx| state(cx).read(cx).light_plan());
    let left: Vec<_> = plan
        .iter()
        .flat_map(|plan| &plan.left_out)
        .map(|left| (left.name.as_str(), left.why))
        .collect();
    assert_eq!(left, [("Power button", LeftOutWhy::PowerButton)]);

    confirm(cx);
    assert_eq!(phase(cx), LightPhase::On);
    assert_eq!(backend.light_writes(), [], "a confirmation only reads");

    ask(set(50), cx);
    ask(set(0), cx);

    assert_eq!(
        backend.light_writes(),
        [red_to_the_rear_ring(128), red_to_the_rear_ring(0)]
    );
    assert_eq!(said(cx), "Sent. Look at your lights to check.");
}

#[gpui_kit::test]
fn turning_control_off_and_sleep_drop_the_confirmation(cx: &mut TestAppContext) {
    let backend = light_up(MockBackend::default(), cx);

    for end in [Request::DisableControl, Request::DisableLightWrites] {
        confirm(cx);
        ask(end, cx);
        ask(set(100), cx);
        assert_eq!(phase(cx), LightPhase::Off);
    }
    confirm(cx);
    cx.update(sleep);
    ask(set(100), cx);

    assert_eq!(phase(cx), LightPhase::Off);
    assert_eq!(backend.light_writes(), []);
}

#[gpui_kit::test]
fn a_write_that_has_not_started_is_dropped(cx: &mut TestAppContext) {
    let backend = light_up(MockBackend::default(), cx);
    confirm(cx);

    cx.update(|cx| {
        send(set(100), cx);
        send(Request::DisableControl, cx);
    });
    cx.run_until_parked();

    assert_eq!(backend.light_writes(), []);
    assert_eq!(said(cx), "Nothing was sent: the light change was stopped.");
}

#[gpui_kit::test]
fn a_second_colour_is_ignored_while_one_is_written(cx: &mut TestAppContext) {
    let backend = light_up(MockBackend::default(), cx);
    confirm(cx);

    cx.update(|cx| {
        send(set(100), cx);
        send(set(50), cx);
    });
    cx.run_until_parked();

    assert_eq!(backend.light_writes(), [red_to_the_rear_ring(255)]);
}

#[gpui_kit::test]
fn names_from_the_model_list_count_and_the_power_button_is_left_out(cx: &mut TestAppContext) {
    let backend = light_up(MockBackend::with_m16_r1_lights(), cx);
    let plan = cx.update(|cx| state(cx).read(cx).light_plan());
    assert!(plan.is_some_and(|plan| plan.names_unchecked() && plan.changes() == 4));
    confirm(cx);

    ask(set(100), cx);

    let sent: Vec<_> = backend
        .light_writes()
        .into_iter()
        .map(|w| w.lights)
        .collect();
    assert_eq!(sent, [vec![(0, 0), (0, 1), (0, 2), (0, 3)]]);
}

#[gpui_kit::test]
fn a_light_without_a_name_is_left_out(cx: &mut TestAppContext) {
    passes(nameless_case(cx));
}

fn nameless_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let mut inventory = MockBackend::with_m16_r1_lights().lighting_inventory()?;
    inventory.devices[0].lights[0].name = " ".to_owned();
    let backend = light_up(MockBackend::with_lights(inventory), cx);
    confirm(cx);

    ask(set(100), cx);

    let sent: Vec<_> = backend
        .light_writes()
        .into_iter()
        .map(|w| w.lights)
        .collect();
    assert_eq!(sent, [vec![(0, 1), (0, 2), (0, 3)]]);
    Ok(())
}

#[gpui_kit::test]
fn with_only_nameless_lights_the_refusal_says_why(cx: &mut TestAppContext) {
    passes(unsure_case(cx));
}

fn unsure_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let mock = lights(|inventory| inventory.devices[0].lights[0].name.clear())?;
    let backend = light_up(mock, cx);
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
fn lights_that_changed_need_a_new_confirmation(cx: &mut TestAppContext) {
    passes(changed_case(cx));
}

fn changed_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = light_up(MockBackend::default(), cx);
    confirm(cx);
    let mut inventory = backend.lighting_inventory()?;
    inventory.devices[0].name.push('2');
    backend.replace_lights(inventory);

    ask(set(100), cx);

    assert_eq!(backend.light_writes(), []);
    assert_eq!(phase(cx), LightPhase::Off);
    confirm(cx);
    ask(set(100), cx);
    assert_eq!(backend.light_writes(), [red_to_the_rear_ring(255)]);
    Ok(())
}

#[gpui_kit::test]
fn a_device_without_a_steady_colour_is_not_written(cx: &mut TestAppContext) {
    passes(device_case(cx));
}

fn device_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    // API 3 shows no steady colour.
    let mock = lights(|inventory| {
        for device in &mut inventory.devices {
            device.api_version = Some(3);
        }
    })?;
    let backend = light_up(mock, cx);
    confirm(cx);
    ask(set(100), cx);
    assert_eq!(backend.light_writes(), []);
    assert_eq!(
        said(cx),
        "Nothing was sent: this device cannot show one steady colour."
    );
    Ok(())
}

#[gpui_kit::test]
fn a_registered_device_that_is_absent_refuses_the_whole_write(cx: &mut TestAppContext) {
    passes(absent_case(cx));
}

fn absent_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let mock = lights(|inventory| {
        let mut absent = inventory.devices[0].clone();
        absent.product_id += 1;
        absent.api_version = None;
        inventory.devices.push(absent);
    })?;
    let backend = light_up(mock, cx);
    confirm(cx);

    ask(set(100), cx);

    assert_eq!(backend.light_writes(), []);
    assert_eq!(
        said(cx),
        "Nothing was sent: a registered light device is not connected."
    );
    Ok(())
}

#[gpui_kit::test]
fn a_failed_send_says_that_lights_may_have_changed(cx: &mut TestAppContext) {
    let _backend = light_up(MockBackend::failing_light_sends(), cx);
    confirm(cx);

    ask(set(100), cx);

    assert_eq!(said(cx), "This failed. Some lights may have changed.");
}

#[gpui_kit::test]
fn nothing_is_sent_while_the_old_light_app_runs(cx: &mut TestAppContext) {
    let backend = Arc::new(MockBackend::default());
    let shared = backend.clone();
    cx.update(|cx| {
        crate::backend::init_with_writer(shared.clone(), cx);
        crate::backend::set_light_writer(shared, cx);
        crate::backend::set_processes(Arc::new(|| vec!["AlienRGB-GUI.exe".to_owned()]), cx);
        crate::service::init(None, cx);
        crate::service::single_copy_held(cx);
    });

    confirm(cx);
    ask(set(100), cx);

    assert_eq!(backend.light_writes(), []);
    assert_eq!(said(cx), "Nothing was sent: close AlienRGB Control first.");
}

#[gpui_kit::test]
fn a_second_copy_of_the_app_cannot_change_the_lights(cx: &mut TestAppContext) {
    let backend = Arc::new(MockBackend::default());
    let shared = backend.clone();
    cx.update(|cx| {
        crate::backend::init_with_writer(shared.clone(), cx);
        crate::backend::set_light_writer(shared, cx);
        crate::service::init(None, cx);
    });

    confirm(cx);
    ask(set(100), cx);

    assert_eq!(phase(cx), LightPhase::Off);
    assert_eq!(backend.light_writes(), []);
    assert_eq!(
        said(cx),
        "Nothing was sent: another copy of the app may be running."
    );
}
