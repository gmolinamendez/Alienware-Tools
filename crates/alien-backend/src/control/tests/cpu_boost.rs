//! Power plan writes go to a scripted stand-in for `powercfg`.

use std::collections::BTreeMap;
use std::sync::mpsc;

use alien_core::{CpuBoost, CpuBoostMode, Readback};

use super::*;
use crate::power_cfg::PowerCfg;
use CpuBoostMode::{Aggressive, Disabled};

const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
pub(super) const ULTIMATE: &str = "6ab4f5ed-2d0e-4562-9b33-7beda7ab1cf9";

pub(super) struct Plans {
    pub(super) active: &'static str,
    /// Plugged in and on battery, by plan.
    pub(super) values: BTreeMap<String, [u32; 2]>,
    /// Commands starting with this fail.
    pub(super) fails: Option<&'static str>,
    hangs: bool,
    /// Reads fail once something was written.
    pub(super) blind_after_write: bool,
    /// How long every run takes.
    delay: Duration,
    /// Every run, including reads.
    pub(super) runs: usize,
    /// Holds the next write until told to go on.
    gate: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
    pub(super) writes: Vec<String>,
}

impl Default for Plans {
    fn default() -> Self {
        Self {
            active: BALANCED,
            values: [(BALANCED, [5, 2]), (ULTIMATE, [0, 0])]
                .map(|(plan, values)| (plan.to_owned(), values))
                .into(),
            fails: None,
            hangs: false,
            blind_after_write: false,
            delay: Duration::ZERO,
            runs: 0,
            gate: None,
            writes: Vec::new(),
        }
    }
}

impl Plans {
    /// The first channel reports that the next write is running, and the
    /// second lets it finish. Dropping the sender does too.
    pub(super) fn block_next_write(&mut self) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (entered, running) = mpsc::channel();
        let (release, held) = mpsc::channel();
        self.gate = Some((entered, held));
        (running, release)
    }

    fn run(&mut self, args: &[&str]) -> Option<String> {
        let command = args.join(" ");
        if self.fails.is_some_and(|verb| command.starts_with(verb)) {
            return None;
        }
        if self.blind_after_write && args.first() == Some(&"/qh") && !self.writes.is_empty() {
            return None;
        }
        if args.first() != Some(&"/qh") {
            self.writes.push(command);
        }
        let plan = match args.get(1) {
            Some(&"SCHEME_CURRENT") => self.active,
            plan => plan.copied().unwrap_or_default(),
        };
        match args {
            ["/qh", ..] => {
                let [ac, dc] = self.values.get(plan)?;
                Some(format!(
                    "Plan: {plan} be337238-0d82-4146-a960-4f3749d470c7 {ac:#010x} {dc:#010x}"
                ))
            }
            [verb @ ("/setacvalueindex" | "/setdcvalueindex"), .., code] => {
                let supply = usize::from(*verb == "/setdcvalueindex");
                self.values.get_mut(plan)?[supply] = code.parse().ok()?;
                Some(String::new())
            }
            _ => Some(String::new()),
        }
    }
}

pub(super) fn power_cfg(plans: Arc<Mutex<Plans>>) -> PowerCfg {
    let run = move |_: &Path, args: &[&str]| {
        let lock = || plans.lock().unwrap_or_else(PoisonError::into_inner);
        let gate = lock().gate.take_if(|_| args.first() != Some(&"/qh"));
        if let Some((entered, held)) = gate {
            // Both fail only if the test has given up.
            let _ = entered.send(());
            let _ = held.recv();
        }
        let mut plans = lock();
        plans.runs += 1;
        std::thread::sleep(plans.delay);
        if plans.hangs {
            return Err(ProcessError::Timeout(Duration::from_secs(1)));
        }
        let text = plans.run(args);
        Ok(ProcessOutput {
            exit_code: Some(i32::from(text.is_none())),
            stdout: text.unwrap_or_default().into_bytes(),
            stderr: Vec::new(),
        })
    };
    PowerCfg::new(Some("powercfg".into()), Box::new(run))
}

impl Rig {
    pub(super) fn plans(&self) -> std::sync::MutexGuard<'_, Plans> {
        self.plans.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn values(&self, plan: &str) -> [u32; 2] {
        self.plans().values.get(plan).copied().unwrap_or_default()
    }
}

pub(super) fn set(rig: &Rig, permit: &CoolingPermit) -> Result<Readback<CpuBoost>, BackendError> {
    rig.control.set_cpu_boost_mode(permit, Aggressive, Disabled)
}

#[test]
fn writes_the_active_plan_and_disabling_puts_the_old_values_back() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;

    let written = set(&rig, &permit)?;
    let report = rig.control.disable(true)?;

    let wanted = CpuBoost {
        plugged_in: 2,
        on_battery: 0,
    };
    assert_eq!(written, Readback::Confirmed(wanted));
    assert!(!report.cpu_boost_left);
    assert_eq!(rig.values(BALANCED), [5, 2]);
    let set = format!("/setacvalueindex {BALANCED} SUB_PROCESSOR PERFBOOSTMODE");
    let battery = format!("/setdcvalueindex {BALANCED} SUB_PROCESSOR PERFBOOSTMODE");
    let activate = "/setactive SCHEME_CURRENT".to_owned();
    assert_eq!(
        rig.plans().writes,
        [
            format!("{set} 2"),
            format!("{battery} 0"),
            activate.clone(),
            format!("{set} 5"),
            format!("{battery} 2"),
            activate,
        ]
    );
    assert!(rig.writes().is_empty(), "the fan tool was not used");
    Ok(())
}

#[test]
fn a_failed_second_write_still_restores_the_first() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    rig.plans().fails = Some("/setdcvalueindex");

    let result = set(&rig, &permit);
    rig.plans().fails = None;
    let report = rig.control.disable(true)?;

    assert!(matches!(result, Err(BackendError::Rejected)));
    assert!(!report.cpu_boost_left);
    assert_eq!(rig.values(BALANCED), [5, 2]);
    Ok(())
}

#[test]
fn a_failed_activation_is_an_error_and_is_tried_again() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    rig.plans().fails = Some("/setactive");

    let result = set(&rig, &permit);
    let disabled = rig.control.disable(true);
    rig.plans().fails = None;
    rig.plans().writes.clear();
    rig.control.disable(true)?;

    assert!(matches!(result, Err(BackendError::Rejected)));
    assert_eq!(disabled, Err(DisableError::CpuBoostNotRestored));
    assert_eq!(rig.values(BALANCED), [5, 2]);
    assert_eq!(rig.plans().writes, ["/setactive SCHEME_CURRENT"]);
    Ok(())
}

#[test]
fn restores_the_plan_it_changed_after_the_user_switches_plans() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    set(&rig, &permit)?;
    rig.plans().active = ULTIMATE;

    rig.control.disable(true)?;

    assert_eq!(rig.values(BALANCED), [5, 2]);
    assert_eq!(rig.values(ULTIMATE), [0, 0]);
    Ok(())
}

#[test]
fn leaves_a_value_something_else_changed() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    set(&rig, &permit)?;
    rig.plans().values.insert(BALANCED.to_owned(), [3, 0]);

    let report = rig.control.disable(true)?;

    assert!(report.cpu_boost_left);
    assert_eq!(rig.values(BALANCED), [3, 2]);
    Ok(())
}

#[test]
fn is_restored_even_if_the_fans_cannot_be() -> TestResult {
    let rig = rig(|_| {});
    let permit = rig.in_manual_mode()?;
    set(&rig, &permit)?;
    rig.machine().tool_missing = true;

    let result = rig.control.disable(true);

    assert!(result.is_err());
    assert_eq!(rig.values(BALANCED), [5, 2]);
    Ok(())
}

#[test]
fn a_stalled_powercfg_is_run_once_per_restore() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    set(&rig, &permit)?;
    rig.plans().hangs = true;
    rig.plans().runs = 0;

    let result = rig.control.disable(true);

    assert_eq!(result, Err(DisableError::CpuBoostNotRestored));
    assert_eq!(rig.plans().runs, 1);
    Ok(())
}

#[test]
fn a_slow_powercfg_is_cut_off_and_finished_later() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    set(&rig, &permit)?;
    rig.plans().delay = Duration::from_millis(600);
    rig.plans().runs = 0;

    let result = rig.control.disable(true);
    let runs = rig.plans().runs;
    rig.plans().delay = Duration::ZERO;
    rig.control.disable(true)?;

    assert_eq!(result, Err(DisableError::CpuBoostNotRestored));
    assert_eq!(runs, 2);
    assert_eq!(rig.values(BALANCED), [5, 2]);
    Ok(())
}

#[test]
fn a_value_left_alone_is_reported_after_the_fans_are_restored() -> TestResult {
    let rig = rig(|_| {});
    let permit = rig.in_manual_mode()?;
    set(&rig, &permit)?;
    rig.plans().values.insert(BALANCED.to_owned(), [3, 0]);
    rig.machine().tool_missing = true;
    let first = rig.control.disable(true);
    rig.machine().tool_missing = false;

    let second = rig.control.disable(true)?;

    assert!(first.is_err());
    assert!(second.cpu_boost_left);
    Ok(())
}

#[test]
fn a_revoked_permit_changes_nothing() -> TestResult {
    let rig = rig(|_| {});
    let (permit, _) = rig.control.enable(false)?;
    rig.control.disable(true)?;

    let result = set(&rig, &permit);

    assert!(matches!(result, Err(BackendError::ControlOff)));
    assert!(rig.plans().writes.is_empty());
    Ok(())
}
