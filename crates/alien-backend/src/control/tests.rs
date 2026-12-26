//! Writes go to a scripted stand-in for `alienfan-cli`. No program is started.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use alien_core::{CpuBoostMode, Percent, Readback, XmpProfile};

use super::*;
use crate::{CliBackend, MockBackend, ProcessError, ProcessOutput};

/// Power mode codes by index, as the stand-in machine holds them.
const MODES: [u8; 3] = [0, 0xa0, 0xa1];
const G_MODE: u8 = 0xab;

#[derive(Default)]
struct Machine {
    mode: u8,
    boost: [u32; 2],
    tcc: u8,
    xmp: u8,
    stage: usize,
    refuses_power: bool,
    /// The next write lands or not, and then reports a timeout.
    times_out: Option<bool>,
    busy_once: bool,
    writes: Vec<String>,
}

impl Machine {
    fn write(&mut self, argument: &str) -> String {
        let (command, value) = argument.split_once('=').unwrap_or((argument, ""));
        let number: usize = value.parse().unwrap_or_default();
        match command {
            "unlock" => self.mode = 0,
            "setpower" if self.refuses_power => return "Power mode error.".to_owned(),
            "setpower" => {
                self.mode = MODES.get(number).copied().unwrap_or_default();
                return format!("Power mode set to Some (name) ({:x})", self.mode);
            }
            "setgmode" if number == 1 => self.mode = G_MODE,
            "setgmode" => self.mode = MODES.get(self.stage).copied().unwrap_or_default(),
            "setfans" => {
                for (fan, boost) in self.boost.iter_mut().zip(value.split(',')) {
                    *fan = boost.parse().unwrap_or_default();
                }
            }
            "settcc" if number < 85 => {
                return "Incorrect TCC value - should be in [85..100]".to_owned();
            }
            "settcc" => self.tcc = u8::try_from(number).unwrap_or_default(),
            "setxmp" => return "XMP switch locked".to_owned(),
            _ => {}
        }
        String::new()
    }

    fn snapshot(&self) -> String {
        let [cpu, gpu] = self.boost;
        format!(
            "Fan CPU 0 RPM: 2000\nFan GPU 1 RPM: 2000\n\
             Fan CPU 0 Max. RPM: 5000\nFan GPU 1 Max. RPM: 5000\n\
             Fan CPU 0 boost: {cpu}\nFan GPU 1 boost: {gpu}\n\
             Fan CPU 0 boost: {cpu}\nFan GPU 1 boost: {gpu}\n\
             Power mode: Some ({:x})\nG-mode is {}\n\
             Current TCC is {} (max 100)\nCurrent XMP profile is {}\n",
            self.mode,
            if self.mode == G_MODE { "On" } else { "Off" },
            self.tcc,
            self.xmp,
        )
    }

    fn run(&mut self, args: &[&str]) -> Result<ProcessOutput, ProcessError> {
        if std::mem::take(&mut self.busy_once) {
            return Err(ProcessError::StillRunning);
        }
        let mut text = "Supported hardware (1) detected, 2 fans, 0 sensors, 3 power states, \
                        G-Mode, TCC, XMP.\n"
            .to_owned();
        match args {
            [] => {}
            [argument] => {
                self.writes.push((*argument).to_owned());
                match self.times_out.take() {
                    Some(lands) => {
                        if lands {
                            self.write(argument);
                        }
                        return Err(ProcessError::Timeout(Duration::from_secs(1)));
                    }
                    None => text += &self.write(argument),
                }
            }
            _ => text += &self.snapshot(),
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: text.into_bytes(),
            stderr: Vec::new(),
        })
    }
}

struct Rig {
    machine: Arc<Mutex<Machine>>,
    backend: Arc<CliBackend>,
    control: CoolingControl,
}

/// A machine in the first BIOS mode.
fn rig(change: impl FnOnce(&mut Machine)) -> Rig {
    let mut machine = Machine {
        mode: 0xa0,
        tcc: 100,
        stage: 1,
        ..Machine::default()
    };
    change(&mut machine);
    let stage: fn() -> u8 = match machine.stage {
        0 => || 0,
        1 => || 1,
        2 => || 2,
        _ => || 9,
    };
    let machine = Arc::new(Mutex::new(machine));
    let shared = Arc::clone(&machine);
    let run_fan = move |_: &Path, args: &[&str]| {
        let mut machine = shared.lock().unwrap_or_else(PoisonError::into_inner);
        machine.run(args)
    };
    let run_rgb = |_: &Path, _: &[&str]| Err(ProcessError::StillRunning);
    let mut backend = CliBackend::with_runners(
        "fan".into(),
        "rgb".into(),
        Box::new(run_fan),
        Box::new(run_rgb),
        || false,
    );
    backend.stored_power_stage = stage;
    let backend = Arc::new(backend);
    let control = CoolingControl::new(backend.clone());
    Rig {
        machine,
        backend,
        control,
    }
}

impl Rig {
    fn machine(&self) -> std::sync::MutexGuard<'_, Machine> {
        self.machine.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn writes(&self) -> Vec<String> {
        self.machine().writes.clone()
    }

    /// Enables control, picks the second BIOS mode and enters manual mode.
    fn in_manual_mode(&self) -> Result<CoolingPermit, BackendError> {
        let (permit, _) = self.control.enable(false)?;
        self.control.set_power_mode(&permit, 2)?;
        self.control.set_manual_mode(&permit)?;
        Ok(permit)
    }
}

fn boosts(values: [u8; 2]) -> Vec<Percent> {
    values
        .iter()
        .filter_map(|&value| Percent::new(value).ok())
        .collect()
}

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn enabling_writes_nothing_and_manual_control_needs_a_return_mode() -> TestResult {
    let rig = rig(|_| {});
    let (permit, confirmer) = rig.control.enable(false)?;

    let manual = rig.control.set_manual_mode(&permit);
    let boost = rig.control.set_fan_boost(&permit, &boosts([50, 50]));
    let first_index = rig.control.set_power_mode(&permit, 0);

    assert!(confirmer.is_none());
    assert!(matches!(manual, Err(BackendError::NoReturnMode)));
    assert!(matches!(boost, Err(BackendError::NoReturnMode)));
    assert!(matches!(first_index, Err(BackendError::NoReturnMode)));
    assert!(rig.writes().is_empty());
    Ok(())
}

#[test]
fn disable_sends_only_indexes_the_user_picked_and_restores_the_mode_first() -> TestResult {
    let rig = rig(|_| {});
    let permit = rig.in_manual_mode()?;
    let applied = rig.control.set_fan_boost(&permit, &boosts([50, 60]))?;

    let report = rig.control.disable(true)?;

    assert_eq!(applied, Readback::Confirmed(vec![50, 60]));
    // The index of the previous mode is unknown, so the chosen one is used.
    assert_eq!(report.applied_mode, Some((0xa1, ModeSource::ReturnMode)));
    assert_eq!(
        rig.writes(),
        [
            "setpower=2",
            "unlock",
            "setfans=50,60",
            "setpower=2",
            "setfans=0,0"
        ]
    );
    let after = rig.control.set_manual_mode(&permit);
    assert!(matches!(after, Err(BackendError::ControlOff)));
    Ok(())
}

#[test]
fn restores_the_previous_mode_once_its_index_is_known() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 1)?;
    rig.control.set_power_mode(&permit, 2)?;

    let report = rig.control.disable(true)?;

    assert_eq!(report.applied_mode, Some((0xa0, ModeSource::Previous)));
    assert_eq!(rig.writes(), ["setpower=1", "setpower=2", "setpower=1"]);
    Ok(())
}

#[test]
fn leaves_manual_mode_even_when_restoring_is_off() -> TestResult {
    let rig = rig(|_| {});
    rig.in_manual_mode()?;

    rig.control.disable(false)?;

    assert_eq!(rig.machine().mode, 0xa1);
    Ok(())
}

#[test]
fn leaves_a_bios_mode_alone_when_restoring_is_off() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;

    let report = rig.control.disable(false)?;

    assert_eq!(report.applied_mode, None);
    assert_eq!(rig.writes(), ["setpower=2"]);
    Ok(())
}

#[test]
fn a_failed_restore_sets_the_fans_to_full_and_can_be_retried() -> TestResult {
    let rig = rig(|_| {});
    let permit = rig.in_manual_mode()?;
    rig.control.set_fan_boost(&permit, &boosts([40, 40]))?;
    rig.machine().refuses_power = true;

    let failed = rig.control.disable(true);

    assert_eq!(
        failed,
        Err(DisableError::StillInManualMode { fans_at_full: true })
    );
    assert_eq!(rig.machine().boost, [100, 100]);
    assert!(!rig.writes().contains(&"setfans=0,0".to_owned()));

    rig.machine().refuses_power = false;
    rig.control.disable(true)?;

    assert_eq!(rig.machine().mode, 0xa1);
    assert_eq!(rig.machine().boost, [0, 0]);
    Ok(())
}

#[test]
fn sends_nothing_for_invalid_input_or_a_permit_that_does_not_apply() -> TestResult {
    let first = rig(|_| {});
    let other = rig(|_| {});
    let (permit, confirmer) = first.control.enable(true)?;
    let confirmer = confirmer.ok_or("no confirmer")?;
    let (foreign, _) = other.control.enable(true)?;

    let results = [
        first.control.set_power_mode(&permit, 3).map(drop),
        first
            .control
            .set_fan_boost(&permit, &boosts([50, 50])[..1])
            .map(drop),
        first
            .control
            .set_tcc(&permit, confirmer.confirm_tcc(101))
            .map(drop),
    ];
    let refused = first.control.set_manual_mode(&foreign);
    let stale = confirmer.confirm_tcc(90);
    first.control.disable(true)?;
    let (renewed, _) = first.control.enable(true)?;
    let outdated = first.control.set_tcc(&renewed, stale);

    for result in results {
        assert!(matches!(result, Err(BackendError::InvalidValue(_))));
    }
    assert!(matches!(refused, Err(BackendError::ControlOff)));
    assert!(matches!(outdated, Err(BackendError::ControlOff)));
    assert!(first.writes().is_empty());
    Ok(())
}

#[test]
fn reports_what_the_machine_says_after_guarded_writes() -> TestResult {
    let rig = rig(|_| {});
    let (permit, confirmer) = rig.control.enable(true)?;
    let confirmer = confirmer.ok_or("no confirmer")?;
    let profile = XmpProfile::new(1).ok_or("no profile")?;

    let accepted = rig.control.set_tcc(&permit, confirmer.confirm_tcc(90))?;
    let too_low = rig.control.set_tcc(&permit, confirmer.confirm_tcc(70));
    let locked = rig.control.set_xmp(&permit, confirmer.confirm_xmp(profile));
    rig.control
        .set_cpu_boost_mode(&permit, CpuBoostMode::Aggressive, CpuBoostMode::Disabled)?;

    assert_eq!(accepted, Readback::Confirmed(90));
    assert!(matches!(
        too_low,
        Err(BackendError::TccOutOfRange { min: 85, max: 100 })
    ));
    assert!(matches!(locked, Err(BackendError::Rejected)));
    assert_eq!(
        rig.writes(),
        ["settcc=90", "settcc=70", "setxmp=1", "setperf=2,0"]
    );
    Ok(())
}

#[test]
fn g_mode_needs_a_usable_stored_mode() -> TestResult {
    let manual_stage = rig(|machine| machine.stage = 0);
    let bad_stage = rig(|machine| machine.stage = 9);
    let (first, _) = manual_stage.control.enable(false)?;
    let (second, _) = bad_stage.control.enable(false)?;

    let without_return_mode = manual_stage.control.set_g_mode(&first, true);
    let out_of_range = bad_stage.control.set_g_mode(&second, true);

    assert!(matches!(
        without_return_mode,
        Err(BackendError::NoReturnMode)
    ));
    assert!(matches!(out_of_range, Err(BackendError::InvalidValue(_))));
    assert!(manual_stage.writes().is_empty() && bad_stage.writes().is_empty());
    Ok(())
}

#[test]
fn restores_a_previous_g_mode_with_the_g_mode_command() -> TestResult {
    let rig = rig(|machine| machine.mode = G_MODE);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_g_mode(&permit, false)?;

    rig.control.disable(true)?;

    assert_eq!(rig.writes(), ["setgmode=0", "setgmode=1"]);
    Ok(())
}

/// Turns G-mode on from the first BIOS mode, then disables control.
fn disable_from_g_mode(rig: &Rig) -> Result<Result<DisableReport, DisableError>, BackendError> {
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_g_mode(&permit, true)?;
    Ok(rig.control.disable(true))
}

#[test]
fn disabling_turns_g_mode_off_with_its_own_command() -> TestResult {
    let rig = rig(|_| {});

    let report = disable_from_g_mode(&rig)??;

    assert_eq!(report.applied_mode, Some((0xa0, ModeSource::Previous)));
    assert_eq!(rig.writes(), ["setgmode=1", "setgmode=0"]);
    Ok(())
}

#[test]
fn g_mode_landing_elsewhere_ends_in_the_return_mode() -> TestResult {
    let rig = rig(|machine| machine.stage = 2);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    rig.control.set_g_mode(&permit, true)?;

    let report = rig.control.disable(true)?;

    assert_eq!(report.applied_mode, Some((0xa1, ModeSource::ReturnMode)));
    assert_eq!(rig.writes(), ["setpower=2", "setgmode=1", "setgmode=0"]);
    Ok(())
}

#[test]
fn g_mode_landing_elsewhere_without_a_return_mode_is_reported() -> TestResult {
    let rig = rig(|machine| machine.stage = 2);

    let result = disable_from_g_mode(&rig)?;

    assert!(matches!(result, Err(DisableError::Incomplete { .. })));
    assert_eq!(rig.writes(), ["setgmode=1", "setgmode=0"]);
    assert_eq!(rig.machine().mode, 0xa1);
    Ok(())
}

#[test]
fn refuses_other_mode_writes_while_g_mode_is_on() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    rig.control.set_g_mode(&permit, true)?;

    let power = rig.control.set_power_mode(&permit, 1);
    let manual = rig.control.set_manual_mode(&permit);

    assert!(matches!(power, Err(BackendError::GModeOn)));
    assert!(matches!(manual, Err(BackendError::GModeOn)));
    assert_eq!(rig.writes(), ["setpower=2", "setgmode=1"]);
    Ok(())
}

#[test]
fn turning_g_mode_off_into_manual_mode_applies_the_return_mode() -> TestResult {
    let rig = rig(|machine| machine.stage = 0);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    rig.control.set_g_mode(&permit, true)?;

    let reached = rig.control.set_g_mode(&permit, false)?;

    assert!(matches!(reached, Readback::Confirmed(mode) if mode.raw == 0xa1));
    assert_eq!(
        rig.writes(),
        ["setpower=2", "setgmode=1", "setgmode=0", "setpower=2"]
    );
    Ok(())
}

#[test]
fn a_failed_exit_from_manual_mode_after_g_mode_sets_the_fans_to_full() -> TestResult {
    let rig = rig(|machine| machine.stage = 0);
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;
    rig.control.set_g_mode(&permit, true)?;
    rig.machine().refuses_power = true;

    let result = rig.control.set_g_mode(&permit, false);

    assert!(matches!(
        result,
        Err(BackendError::StillInManualMode { fans_at_full: true })
    ));
    assert_eq!(rig.machine().boost, [100, 100]);
    assert!(!rig.writes().contains(&"setfans=0,0".to_owned()));
    Ok(())
}

#[test]
fn g_mode_that_cannot_be_left_safely_asks_for_the_keyboard_key() -> TestResult {
    let rig = rig(|machine| {
        machine.mode = G_MODE;
        machine.stage = 0;
    });
    let (permit, _) = rig.control.enable(false)?;

    let results = [
        rig.control.set_g_mode(&permit, false).map(drop),
        rig.control.set_power_mode(&permit, 1).map(drop),
        rig.control.set_manual_mode(&permit).map(drop),
    ];

    for result in results {
        assert!(matches!(result, Err(BackendError::GModeNeedsKeyboard)));
    }
    assert!(rig.writes().is_empty());
    Ok(())
}

#[test]
fn trusts_the_read_back_over_a_timeout() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    rig.control.set_power_mode(&permit, 2)?;

    rig.machine().times_out = Some(true);
    let landed = rig.control.set_manual_mode(&permit)?;
    rig.machine().times_out = Some(false);
    let lost = rig.control.set_fan_boost(&permit, &boosts([30, 30]));
    rig.control.disable(false)?;

    assert!(matches!(landed, Readback::Confirmed(_)));
    assert!(matches!(lost, Err(BackendError::Process(_))));
    assert_eq!(rig.machine().mode, 0xa1);
    Ok(())
}

#[test]
fn disable_waits_for_a_running_read_and_a_process_still_exiting() -> TestResult {
    let rig = rig(|_| {});
    rig.in_manual_mode()?;
    rig.machine().busy_once = true;
    let poll = rig.backend.fans.lock();

    let disabled = thread::scope(|scope| {
        let disabling = scope.spawn(|| rig.control.disable(true));
        thread::sleep(Duration::from_millis(100));
        drop(poll);
        disabling.join()
    });

    assert!(matches!(disabled, Ok(Ok(_))));
    assert_eq!(rig.machine().mode, 0xa1);
    Ok(())
}

#[test]
fn refuses_to_enable_without_a_readable_power_mode() {
    let run_fan = |_: &Path, args: &[&str]| {
        let mut text = "Supported hardware (1) detected, 1 fans, 0 sensors, 1 power states.\n\
                        Fan 0 RPM: 1\nFan 0 Max. RPM: 1\nFan 0 boost: 0\nFan 0 boost: 0\n\
                        Power mode error.\nG-mode is On\n";
        if args.is_empty() {
            text = text.split('\n').next().unwrap_or_default();
        }
        Ok(ProcessOutput {
            exit_code: Some(0),
            stdout: text.into(),
            stderr: Vec::new(),
        })
    };
    let run_rgb = |_: &Path, _: &[&str]| Err(ProcessError::StillRunning);
    let backend = CliBackend::with_runners(
        "fan".into(),
        "rgb".into(),
        Box::new(run_fan),
        Box::new(run_rgb),
        || false,
    );

    let result = CoolingControl::new(Arc::new(backend)).enable(false);

    assert!(matches!(result, Err(BackendError::Unreadable(_))));
}

#[test]
fn the_mock_keeps_what_was_written() -> TestResult {
    let backend = Arc::new(MockBackend::default());
    let control = CoolingControl::new(backend.clone());
    let (permit, _) = control.enable(false)?;
    control.set_power_mode(&permit, 2)?;
    control.set_manual_mode(&permit)?;
    control.set_fan_boost(&permit, &boosts([70, 80]))?;

    let manual = backend.settled_snapshot()?;
    control.disable(true)?;
    let restored = backend.settled_snapshot()?;

    assert_eq!(manual.is_manual_mode(), Some(true));
    assert_eq!(manual.fans.first().and_then(|fan| fan.boost), Some(70));
    assert_eq!(restored.is_manual_mode(), Some(false));
    assert_eq!(restored.fans.first().and_then(|fan| fan.boost), Some(0));
    Ok(())
}
