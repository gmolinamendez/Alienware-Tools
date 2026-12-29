//! The old boost values survive a crash. A "crash" is a new control over the
//! same plans with nothing remembered.

use alien_core::BoostRecord;
use alien_core::CpuBoostMode::{Aggressive, Disabled, Efficient};
use alien_core::Readback;

use super::*;

const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";

#[derive(Default)]
struct Keeper {
    record: Mutex<Option<BoostRecord>>,
    refuses: bool,
    /// How many plan writes there had been at the first save.
    writes_before_save: Mutex<Option<usize>>,
    plans: Option<Arc<Mutex<cpu_boost::Plans>>>,
}

impl Keeper {
    fn saved(&self) -> Option<BoostRecord> {
        let record = self.record.lock().unwrap_or_else(PoisonError::into_inner);
        record.clone()
    }
}

impl BoostKeeper for Keeper {
    fn load(&self) -> Option<BoostRecord> {
        self.saved()
    }

    fn save(&self, record: &BoostRecord) -> Result<(), BackendError> {
        if self.refuses {
            return Err(BackendError::NotRecorded);
        }
        if let Some(plans) = &self.plans {
            let writes = plans
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .writes
                .len();
            let mut first = self.writes_before_save.lock();
            first
                .as_mut()
                .map(|first| first.get_or_insert(writes))
                .map_err(|_| BackendError::NotRecorded)?;
        }
        *self.record.lock().unwrap_or_else(PoisonError::into_inner) = Some(record.clone());
        Ok(())
    }

    fn delete(&self) {
        *self.record.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// A run of the app over the rig's plans, keeping its record in `keeper`.
fn run(rig: &Rig, keeper: &Arc<Keeper>) -> Arc<CoolingControl> {
    let control = Arc::new(CoolingControl::new(rig.backend.clone()));
    control.keep_boost_record(keeper.clone());
    control
}

fn apply(control: &CoolingControl) -> Result<CoolingPermit, Box<dyn std::error::Error>> {
    let (permit, _) = control.enable(false)?;
    control.set_cpu_boost_mode(&permit, Aggressive, Disabled)?;
    Ok(permit)
}

#[test]
fn the_record_is_saved_before_the_first_write() -> TestResult {
    let rig = rig(|_| {});
    let keeper = Arc::new(Keeper {
        plans: Some(rig.plans.clone()),
        ..Keeper::default()
    });

    apply(&run(&rig, &keeper))?;

    let first = keeper.writes_before_save.lock().map(|first| *first);
    assert_eq!(first.ok().flatten(), Some(0));
    assert!(
        keeper
            .saved()
            .is_some_and(|record| record.contains_key(BALANCED))
    );
    Ok(())
}

#[test]
fn a_record_that_cannot_be_saved_stops_the_write() -> TestResult {
    let rig = rig(|_| {});
    let keeper = Arc::new(Keeper {
        refuses: true,
        ..Keeper::default()
    });
    let control = run(&rig, &keeper);
    let (permit, _) = control.enable(false)?;

    let result = control.set_cpu_boost_mode(&permit, Aggressive, Disabled);
    control.disable(true)?;

    assert!(matches!(result, Err(BackendError::NotRecorded)));
    assert!(rig.plans().writes.is_empty());
    Ok(())
}

#[test]
fn two_crashes_in_a_row_still_lead_back_to_the_first_values() -> TestResult {
    let rig = rig(|_| {});
    let keeper = Arc::new(Keeper::default());
    apply(&run(&rig, &keeper))?;

    let second = run(&rig, &keeper);
    let (permit, _) = second.enable(false)?;
    second.set_cpu_boost_mode(&permit, Efficient, Efficient)?;

    let third = run(&rig, &keeper);
    assert!(third.unrestored_boost().is_some());
    let (permit, _) = third.enable(false)?;
    third.restore_unrestored_boost(&permit)?;

    // 5 is a mode the menu does not offer.
    assert_eq!(rig.values(BALANCED), [5, 2]);
    assert_eq!(keeper.saved(), None);
    assert!(!third.unrestored_boost().is_some());
    Ok(())
}

#[test]
fn turning_control_off_after_a_later_write_restores_the_older_values() -> TestResult {
    let rig = rig(|_| {});
    let keeper = Arc::new(Keeper::default());
    apply(&run(&rig, &keeper))?;
    let second = run(&rig, &keeper);
    let (permit, _) = second.enable(false)?;
    second.set_cpu_boost_mode(&permit, Efficient, Disabled)?;

    second.disable(true)?;

    assert_eq!(rig.values(BALANCED), [5, 2]);
    assert_eq!(keeper.saved(), None);
    Ok(())
}

#[test]
fn what_something_else_changed_is_dropped_from_the_record() -> TestResult {
    let rig = rig(|_| {});
    let keeper = Arc::new(Keeper::default());
    apply(&run(&rig, &keeper))?;
    rig.plans().values.insert(BALANCED.to_owned(), [1, 1]);
    rig.plans().writes.clear();

    let unrestored = run(&rig, &keeper).unrestored_boost().is_some();

    assert!(!unrestored);
    assert_eq!(keeper.saved(), None);
    assert!(rig.plans().writes.is_empty());
    Ok(())
}

#[test]
fn another_active_plan_keeps_the_record_and_is_not_touched() -> TestResult {
    let rig = rig(|_| {});
    let keeper = Arc::new(Keeper::default());
    apply(&run(&rig, &keeper))?;
    rig.plans().active = cpu_boost::ULTIMATE;
    rig.plans().writes.clear();
    let next = run(&rig, &keeper);

    assert!(!next.unrestored_boost().is_some());
    let (permit, _) = next.enable(false)?;
    next.restore_unrestored_boost(&permit)?;
    next.disable(true)?;

    assert!(keeper.saved().is_some());
    assert!(rig.plans().writes.is_empty());
    Ok(())
}

#[test]
fn a_restore_that_cannot_be_activated_keeps_the_record() -> TestResult {
    let rig = rig(|_| {});
    let keeper = Arc::new(Keeper::default());
    apply(&run(&rig, &keeper))?;
    let next = run(&rig, &keeper);
    let (permit, _) = next.enable(false)?;
    rig.plans().fails = Some("/setactive");

    let result = next.restore_unrestored_boost(&permit);

    assert!(matches!(result, Err(BackendError::Rejected)));
    assert!(keeper.saved().is_some());
    rig.plans().fails = None;
    rig.plans().writes.clear();
    next.disable(true)?;
    assert_eq!(rig.plans().writes, ["/setactive SCHEME_CURRENT"]);
    Ok(())
}

#[test]
fn a_restore_that_cannot_be_read_back_is_not_called_a_failure_or_a_success() -> TestResult {
    let rig = rig(|_| {});
    let keeper = Arc::new(Keeper::default());
    apply(&run(&rig, &keeper))?;
    let next = run(&rig, &keeper);
    let (permit, _) = next.enable(false)?;
    rig.plans().writes.clear();
    rig.plans().blind_after_write = true;

    let result = next.restore_unrestored_boost(&permit)?;

    assert_eq!(result, Some(Readback::Unknown));
    assert!(keeper.saved().is_some());
    Ok(())
}

#[test]
fn a_plan_switched_before_the_press_puts_nothing_back() -> TestResult {
    let rig = rig(|_| {});
    let keeper = Arc::new(Keeper::default());
    apply(&run(&rig, &keeper))?;
    let next = run(&rig, &keeper);
    let (permit, _) = next.enable(false)?;
    rig.plans().active = cpu_boost::ULTIMATE;

    assert_eq!(next.restore_unrestored_boost(&permit)?, None);
    Ok(())
}

#[test]
fn a_record_of_many_plans_costs_one_run_of_the_tool() -> TestResult {
    let rig = rig(|_| {});
    let keeper = Arc::new(Keeper::default());
    apply(&run(&rig, &keeper))?;
    let mut record = keeper.saved().ok_or("no record")?;
    let slots = record.get(BALANCED).cloned().ok_or("no plan")?;
    record.extend((0..20).map(|number| (format!("plan {number}"), slots.clone())));
    keeper.save(&record)?;
    let before = rig.plans().runs;

    assert!(run(&rig, &keeper).unrestored_boost().is_some());
    assert_eq!(rig.plans().runs - before, 1);
    Ok(())
}

#[test]
fn putting_the_old_mode_back_needs_control_on() -> TestResult {
    let rig = rig(|_| {});
    let keeper = Arc::new(Keeper::default());
    apply(&run(&rig, &keeper))?;
    let next = run(&rig, &keeper);
    let (permit, _) = next.enable(false)?;
    next.disable(true)?;
    rig.plans().writes.clear();

    let result = next.restore_unrestored_boost(&permit);

    assert!(matches!(result, Err(BackendError::ControlOff)));
    assert!(rig.plans().writes.is_empty());
    Ok(())
}

#[test]
fn a_plan_that_is_not_an_identifier_never_reaches_the_tool() -> TestResult {
    let plans = Arc::new(Mutex::new(cpu_boost::Plans::default()));
    let power_cfg = cpu_boost::power_cfg(plans.clone());

    let read = power_cfg.read(Some("/delete"));

    assert!(matches!(read, Err(BackendError::InvalidValue(_))));
    assert_eq!(plans.lock().map(|plans| plans.runs).ok(), Some(0));
    Ok(())
}
