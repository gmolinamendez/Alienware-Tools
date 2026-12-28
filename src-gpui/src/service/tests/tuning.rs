//! Temperature limit, XMP profile and CPU boost, against the mock.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use alien_backend::{Command, PlanBoost, PlanWrite, ThermalWriter, Written};
use alien_core::{CpuBoost, CpuBoostMode, PowerMode, XmpProfile};

use super::config::passes;
use super::control::{ask, curves, curves_confirmed, mode, read, until};
// Named so that they win over the ones `super::*` may bring.
use super::*;
use crate::service::processes::Processes;
use crate::service::{Control, Setting, WriteOutcome};

type Probe = Box<dyn Fn() -> bool + Send>;

/// The mock, which can refuse a temperature limit and notes whether the
/// session was free while the boost mode was written.
#[derive(Default)]
struct Tool {
    mock: MockBackend,
    refuses_limit: AtomicBool,
    session_free: Mutex<Option<Probe>>,
    held_up: AtomicBool,
    running: Mutex<Vec<String>>,
    /// The data folder. The old boost mode is kept there before a write.
    folder: Option<Folder>,
}

impl ReadBackend for Tool {
    fn capabilities(&self) -> Result<Capabilities, BackendError> {
        self.mock.capabilities()
    }

    fn thermal_snapshot(&self) -> Result<ThermalSnapshot, BackendError> {
        self.mock.thermal_snapshot()
    }

    fn lighting_inventory(&self) -> Result<LightingInventory, BackendError> {
        self.mock.lighting_inventory()
    }

    fn cpu_boost(&self) -> Result<CpuBoost, BackendError> {
        self.mock.cpu_boost()
    }
}

impl ThermalWriter for Tool {
    fn write(&self, command: &Command) -> Result<Written, BackendError> {
        if self.refuses_limit.load(Ordering::SeqCst) {
            return Err(BackendError::TccOutOfRange { min: 80, max: 100 });
        }
        self.mock.write(command)
    }

    fn plan_boost(&self, plan: Option<&str>) -> Result<PlanBoost, BackendError> {
        self.mock.plan_boost(plan)
    }

    fn write_plan(&self, write: &PlanWrite) -> Result<(), BackendError> {
        let probe = self.session_free.lock();
        let probe = probe.unwrap_or_else(PoisonError::into_inner);
        if probe.as_ref().is_some_and(|free| !free()) {
            self.held_up.store(true, Ordering::SeqCst);
        }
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

impl Tool {
    fn values(&self) -> Result<(u8, u8, CpuBoost), BackendError> {
        let snapshot = self.mock.thermal_snapshot()?;
        let tcc = snapshot.tcc.ok_or(BackendError::Unreadable("TCC"))?;
        let xmp = snapshot
            .xmp_profile
            .ok_or(BackendError::Unreadable("XMP"))?;
        Ok((tcc.current, xmp, self.mock.cpu_boost()?))
    }

    fn run_now(&self, names: &[&str]) {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        *running = names.iter().map(|&name| name.to_owned()).collect();
    }
}

fn overclocking(on: bool, cx: &mut TestAppContext) {
    let mut config = AppConfig::default();
    config.settings.cooling.overclocking_controls = on;
    cx.update(|cx| change_settings(&config, cx));
    cx.run_until_parked();
}

/// The only running copy, with control on.
fn enabled(overclocking_on: bool, cx: &mut TestAppContext) -> Arc<Tool> {
    let tool = Arc::new(Tool {
        folder: Folder::new().ok(),
        ..Tool::default()
    });
    tool.run_now(&["other.exe"]);
    let listed = tool.clone();
    let processes: Processes = Arc::new(move || {
        let running = listed.running.lock();
        running.unwrap_or_else(PoisonError::into_inner).clone()
    });
    cx.update(|cx| {
        crate::backend::init_with_writer(tool.clone(), cx);
        crate::backend::set_processes(processes, cx);
        crate::service::init(tool.folder.as_ref().map(Folder::store), cx);
    });
    cx.run_until_parked();
    cx.update(crate::service::single_copy_held);
    overclocking(overclocking_on, cx);
    ask(Request::EnableControl, cx);
    tool
}

fn boost() -> (Setting, Request) {
    let request = Request::ApplyCpuBoost {
        plugged_in: CpuBoostMode::Disabled,
        on_battery: CpuBoostMode::Aggressive,
    };
    (Setting::CpuBoost, request)
}

/// One request of each kind.
fn requests() -> Vec<(Setting, Request)> {
    let limit = (Setting::Tcc, Request::ApplyTcc { celsius: 90 });
    let profile = XmpProfile::new(1).map(|profile| Request::ApplyXmp { profile });
    let memory = profile.map(|request| (Setting::Xmp, request));
    let all: Vec<_> = [Some(limit), memory, Some(boost())]
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(all.len(), 3);
    all
}

fn outcome(setting: Setting, cx: &mut TestAppContext) -> Option<WriteOutcome> {
    read(cx, |control| {
        let write = control.last_write_of(setting);
        write.map(|write| write.outcome.clone())
    })
}

fn boost_shown(cx: &mut TestAppContext) -> Option<CpuBoost> {
    read(cx, |control| {
        control
            .cpu_boost()
            .and_then(|read| read.as_ref().ok().copied())
    })
}

#[gpui_kit::test]
fn each_value_is_written_and_only_the_boost_mode_goes_back(cx: &mut TestAppContext) {
    let tool = enabled(true, cx);
    let before = tool.values().ok();
    ask(Request::ReadCpuBoost, cx);
    assert_eq!(boost_shown(cx), tool.mock.cpu_boost().ok());

    for (setting, request) in requests() {
        ask(request, cx);
        assert!(
            matches!(outcome(setting, cx), Some(WriteOutcome::Confirmed)),
            "{setting:?}"
        );
    }

    let written = tool.values().ok();
    assert_ne!(written, before);
    assert_eq!(boost_shown(cx), written.map(|values| values.2));
    ask(Request::DisableControl, cx);
    let after = tool.values().ok();
    assert_eq!(after.map(|values| values.2), before.map(|values| values.2));
    assert_eq!(boost_shown(cx), after.map(|values| values.2));
    // The guarded values stay as the user set them.
    assert_eq!(after.map(|values| (values.0, values.1)), Some((90, 1)));
}

#[gpui_kit::test]
fn nothing_is_written_while_control_is_off(cx: &mut TestAppContext) {
    let tool = enabled(true, cx);
    ask(Request::DisableControl, cx);
    let before = tool.values().ok();

    for (setting, request) in requests() {
        ask(request, cx);
        assert!(
            matches!(
                outcome(setting, cx),
                Some(WriteOutcome::Failed(error)) if matches!(*error, BackendError::ControlOff)
            ),
            "{setting:?}"
        );
    }
    assert_eq!(tool.values().ok(), before);
}

#[gpui_kit::test]
fn nothing_is_written_beside_an_old_app(cx: &mut TestAppContext) {
    let tool = enabled(true, cx);
    let before = tool.values().ok();
    tool.run_now(&["alienfan-gui.exe"]);

    for (setting, request) in requests() {
        ask(request, cx);
        assert!(
            matches!(outcome(setting, cx), Some(WriteOutcome::NotStarted(_))),
            "{setting:?}"
        );
    }
    assert_eq!(tool.values().ok(), before);
}

#[gpui_kit::test]
fn guarded_values_need_the_setting_now_and_when_control_was_enabled(cx: &mut TestAppContext) {
    let tool = enabled(false, cx);
    let before = tool.values().ok();
    let tcc = || Request::ApplyTcc { celsius: 90 };
    let refused = |cx: &mut TestAppContext| match outcome(Setting::Tcc, cx) {
        Some(WriteOutcome::NotStarted(reason)) => Some(reason),
        _ => None,
    };

    overclocking(true, cx);
    ask(tcc(), cx);
    assert!(refused(cx).is_some_and(|reason| reason.contains("off and on again")));

    ask(Request::DisableControl, cx);
    ask(Request::EnableControl, cx);
    overclocking(false, cx);
    ask(tcc(), cx);
    assert!(refused(cx).is_some_and(|reason| reason.contains("off in Settings")));
    assert_eq!(tool.values().ok(), before);
}

#[gpui_kit::test]
fn a_refused_limit_tells_the_range(cx: &mut TestAppContext) {
    let tool = enabled(true, cx);
    assert_eq!(read(cx, Control::tcc_range), None);
    tool.refuses_limit.store(true, Ordering::SeqCst);

    ask(Request::ApplyTcc { celsius: 70 }, cx);

    assert_eq!(read(cx, Control::tcc_range), Some((80, 100)));
}

#[gpui_kit::test]
fn the_session_is_free_while_the_boost_mode_is_written(cx: &mut TestAppContext) {
    let tool = enabled(true, cx);
    let free = cx.update(|cx| state(cx).read(cx).session_probe());
    *tool
        .session_free
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = free.map(|free| Box::new(free) as Probe);

    let (setting, request) = boost();
    ask(request, cx);

    assert!(matches!(
        outcome(setting, cx),
        Some(WriteOutcome::Confirmed)
    ));
    assert!(!tool.held_up.load(Ordering::SeqCst));
}

#[gpui_kit::test]
fn another_setting_does_not_hide_how_the_mode_went(cx: &mut TestAppContext) {
    enabled(true, cx);
    ask(Request::ApplyPowerMode { index: 1 }, cx);

    for (_, request) in requests() {
        ask(request, cx);
    }

    let mode_write = read(cx, |control| {
        control.last_write().map(|write| write.setting)
    });
    assert_eq!(mode_write, Some(Setting::PowerMode));
    // The boost mode is put back, so its success is forgotten with control.
    ask(Request::DisableControl, cx);
    assert!(outcome(Setting::CpuBoost, cx).is_none());
    assert!(matches!(
        outcome(Setting::Tcc, cx),
        Some(WriteOutcome::Confirmed)
    ));
}

#[gpui_kit::test]
fn they_are_written_while_curves_hold_the_fans(cx: &mut TestAppContext) {
    passes(while_curves_run(cx));
}

fn while_curves_run(cx: &mut TestAppContext) -> Result<(), BoxError> {
    let tool = enabled(true, cx);
    ask(Request::ApplyPowerMode { index: 1 }, cx);
    ask(Request::ApplyCurves(curves(&tool.mock, &[0, 1])?), cx);
    until(cx, |control| {
        control.last_write().is_some_and(curves_confirmed)
    })?;

    for (setting, request) in requests() {
        ask(request, cx);
        assert!(
            matches!(outcome(setting, cx), Some(WriteOutcome::Confirmed)),
            "{setting:?}"
        );
    }

    assert!(read(cx, Control::curves_running));
    ask(Request::DisableControl, cx);
    assert_ne!(mode(&tool.mock)?, Some(PowerMode::MANUAL_RAW));
    Ok(())
}
