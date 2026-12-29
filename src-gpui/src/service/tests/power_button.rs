//! Saving colours to the power button, against the mock.

use std::sync::{Arc, Mutex, PoisonError};

use alien_backend::{LightCommand, LightingState, LightingWriter, MockBackend};
use alien_core::{AppConfig, LightingInventory, Rgb};

use super::config::passes;
use super::control::{ask, sleep};
use super::*;
use crate::service::{PowerPlan, PowerResult};

const RED: Rgb = Rgb {
    red: 255,
    green: 0,
    blue: 0,
};
const BLUE: Rgb = Rgb {
    red: 0,
    green: 0,
    blue: 255,
};
const SENT: &str = "Sent. Look at the button to check.";

/// The m16 R1's lights, keeping every command in full: the mock alone does not
/// keep the battery colour.
struct Recording {
    mock: MockBackend,
    commands: Mutex<Vec<String>>,
    /// As if the tool had started before anything could stop it.
    started: AtomicBool,
}

impl Recording {
    fn commands(&self) -> Vec<String> {
        let commands = self.commands.lock();
        commands.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl ReadBackend for Recording {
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

impl LightingWriter for Recording {
    fn state_for_write(&self) -> Result<LightingState, BackendError> {
        self.mock.state_for_write()
    }

    fn send(
        &self,
        command: &LightCommand,
        stopped: &dyn Fn() -> bool,
    ) -> Result<bool, BackendError> {
        if !self.started.load(Ordering::SeqCst) && stopped() {
            return Ok(false);
        }
        let commands = self.commands.lock();
        let mut commands = commands.unwrap_or_else(PoisonError::into_inner);
        commands.push(format!("{command:?}"));
        Ok(true)
    }
}

fn m16(running: &'static [&'static str], copy: bool, cx: &mut TestAppContext) -> Arc<Recording> {
    let backend = Arc::new(Recording {
        mock: MockBackend::with_m16_r1_lights(),
        commands: Mutex::default(),
        started: AtomicBool::new(false),
    });
    let shared = backend.clone();
    cx.update(|cx| {
        crate::backend::init_with_writer(Arc::new(MockBackend::default()), cx);
        // The lights are read from, and written to, the recording one.
        crate::backend::init_with(shared.clone(), cx);
        crate::backend::set_light_writer(shared, cx);
        if !running.is_empty() {
            let names = running
                .iter()
                .map(|&name| name.to_owned())
                .collect::<Vec<_>>();
            crate::backend::set_processes(Arc::new(move || names.clone()), cx);
        }
        crate::service::init(None, cx);
        if copy {
            crate::service::single_copy_held(cx);
        }
    });
    cx.run_until_parked();
    ask(Request::ReadLighting, cx);
    backend
}

fn ready(cx: &mut TestAppContext) -> Arc<Recording> {
    m16(&[], true, cx)
}

fn plan(cx: &mut TestAppContext) -> Option<PowerPlan> {
    cx.update(|cx| state(cx).read(cx).power_plan())
}

fn save(shown: PowerPlan) -> Request {
    Request::SetPowerButton {
        plugged_in: RED,
        on_battery: BLUE,
        shown,
    }
}

fn said(cx: &mut TestAppContext) -> String {
    let result = cx.update(|cx| state(cx).read(cx).power_result().cloned());
    result.map_or_else(String::new, |result: PowerResult| result.message())
}

fn monitoring(on: bool, cx: &mut gpui_kit::App) {
    let mut config = AppConfig::default();
    config.settings.monitoring.enabled = on;
    change_settings(&config, cx);
}

#[gpui_kit::test]
fn both_colours_go_to_light_4_in_their_order(cx: &mut TestAppContext) {
    passes(order_case(cx));
}

fn order_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    let shown = plan(cx).ok_or("no button")?;

    ask(save(shown), cx);

    assert_eq!(
        backend.commands(),
        [
            "LightCommand(PowerButton { plugged_in: Rgb { red: 255, green: 0, blue: 0 }, \
          on_battery: Rgb { red: 0, green: 0, blue: 255 }, lights: [(0, 4)] })"
        ]
    );
    assert_eq!(said(cx), SENT);
    Ok(())
}

#[gpui_kit::test]
fn change_lights_never_writes_the_power_button(cx: &mut TestAppContext) {
    let backend = ready(cx);
    assert!(backend.commands().is_empty(), "nothing at startup");

    ask(Request::EnableLightWrites, cx);
    let colour = RED;
    ask(
        Request::SetLights {
            colour,
            brightness: 100,
        },
        cx,
    );

    let commands = backend.commands();
    assert_eq!(commands.len(), 1);
    assert!(!commands[0].contains("PowerButton"), "{commands:?}");
}

#[gpui_kit::test]
fn a_second_copy_is_refused(cx: &mut TestAppContext) {
    passes(refused_case(
        &[],
        false,
        "another copy of the app may be running",
        cx,
    ));
}

#[gpui_kit::test]
fn nothing_is_saved_while_the_old_light_app_runs(cx: &mut TestAppContext) {
    let running = &["AlienRGB-GUI.exe"];
    passes(refused_case(
        running,
        true,
        "close AlienRGB Control first",
        cx,
    ));
}

fn refused_case(
    running: &'static [&'static str],
    copy: bool,
    why: &str,
    cx: &mut TestAppContext,
) -> Result<(), BoxError> {
    let backend = m16(running, copy, cx);
    let shown = plan(cx).ok_or("no button")?;

    ask(save(shown), cx);

    assert!(backend.commands().is_empty());
    assert_eq!(said(cx), format!("Nothing was sent: {why}."));
    Ok(())
}

#[gpui_kit::test]
fn monitoring_off_refuses_a_save(cx: &mut TestAppContext) {
    passes(monitoring_case(cx));
}

fn monitoring_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    let shown = plan(cx).ok_or("no button")?;
    cx.update(|cx| monitoring(false, cx));
    cx.run_until_parked();
    let why = plan(cx).and_then(|plan| plan.refusal());
    assert_eq!(why, Some("turn monitoring on first"));

    ask(save(shown), cx);

    assert!(backend.commands().is_empty());
    assert_eq!(said(cx), "Nothing was sent: turn monitoring on first.");
    Ok(())
}

#[gpui_kit::test]
fn what_turns_things_off_drops_a_save_not_yet_started(cx: &mut TestAppContext) {
    passes(dropped_case(cx));
}

fn dropped_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    let ends: [fn(&mut gpui_kit::App); 4] = [
        |cx| send(Request::DisableControl, cx),
        |cx| send(Request::DisableLightWrites, cx),
        sleep,
        |cx| monitoring(false, cx),
    ];
    for (number, end) in ends.into_iter().enumerate() {
        let shown = plan(cx).ok_or("no button")?;
        cx.update(|cx| {
            send(save(shown), cx);
            end(cx);
        });
        cx.run_until_parked();

        assert!(backend.commands().is_empty(), "end {number}");
        assert_eq!(
            said(cx),
            "Nothing was sent: the light change was stopped.",
            "end {number}"
        );
    }
    Ok(())
}

#[gpui_kit::test]
fn a_save_that_already_started_keeps_its_result(cx: &mut TestAppContext) {
    passes(started_case(cx));
}

fn started_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    backend.started.store(true, Ordering::SeqCst);
    let shown = plan(cx).ok_or("no button")?;

    cx.update(|cx| {
        send(save(shown), cx);
        send(Request::DisableControl, cx);
    });
    cx.run_until_parked();

    assert_eq!(backend.commands().len(), 1);
    assert_eq!(said(cx), SENT);
    Ok(())
}

#[gpui_kit::test]
fn a_button_that_differs_from_the_one_shown_is_not_written(cx: &mut TestAppContext) {
    passes(changed_case(cx));
}

fn changed_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    let shown = plan(cx).ok_or("no button")?;
    let mut inventory = backend.lighting_inventory()?;
    let mut absent = inventory.devices[0].clone();
    absent.product_id += 1;
    absent.api_version = None;
    inventory.devices.push(absent);
    backend.mock.replace_lights(inventory);

    ask(save(shown), cx);

    assert!(backend.commands().is_empty());
    assert_eq!(
        said(cx),
        "Nothing was sent: the lights changed, look again and confirm once more."
    );
    let why = plan(cx).and_then(|plan| plan.refusal());
    assert_eq!(why, Some("a light this laptop knows is not connected"));
    Ok(())
}

#[gpui_kit::test]
fn a_controller_that_went_away_is_not_written(cx: &mut TestAppContext) {
    passes(gone_case(cx));
}

fn gone_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    let shown = plan(cx).ok_or("no button")?;
    let mut inventory = backend.lighting_inventory()?;
    inventory.devices[0].api_version = None;
    backend.mock.replace_lights(inventory);

    ask(save(shown), cx);

    assert!(backend.commands().is_empty());
    assert!(said(cx).starts_with("Nothing was sent: "), "{}", said(cx));
    assert!(!said(cx).contains("device"), "{}", said(cx));
    Ok(())
}

#[gpui_kit::test]
fn one_light_write_runs_at_a_time(cx: &mut TestAppContext) {
    passes(one_at_a_time_case(cx));
}

fn one_at_a_time_case(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let backend = ready(cx);
    let shown = plan(cx).ok_or("no button")?;
    ask(Request::EnableLightWrites, cx);
    let lights = || Request::SetLights {
        colour: RED,
        brightness: 100,
    };

    cx.update(|cx| {
        send(save(shown.clone()), cx);
        send(lights(), cx);
    });
    cx.run_until_parked();
    cx.update(|cx| {
        send(lights(), cx);
        send(save(shown), cx);
    });
    cx.run_until_parked();

    let commands = backend.commands();
    assert_eq!(commands.len(), 2, "{commands:?}");
    assert!(commands[0].contains("PowerButton"));
    assert!(commands[1].contains("Effects"));
    assert_eq!(
        said(cx),
        "Nothing was sent: another light change is still running."
    );
    Ok(())
}

#[gpui_kit::test]
fn a_laptop_without_the_known_controller_offers_nothing(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mock = Arc::new(MockBackend::default());
        crate::backend::init_with_writer(mock.clone(), cx);
        crate::backend::set_light_writer(mock, cx);
        crate::service::init(None, cx);
    });
    ask(Request::ReadLighting, cx);

    assert_eq!(plan(cx), None);
}

#[gpui_kit::test]
fn a_run_without_a_light_writer_offers_nothing(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let mock = Arc::new(MockBackend::with_m16_r1_lights());
        crate::backend::init_with(mock, cx);
        crate::service::init(None, cx);
    });
    ask(Request::ReadLighting, cx);

    assert_eq!(plan(cx), None);
}
