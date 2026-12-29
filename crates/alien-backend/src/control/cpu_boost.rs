//! The CPU boost mode: writing it, and putting the old values back.

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{MutexGuard, PoisonError};
use std::time::Instant;

use alien_core::{BoostChange, BoostRecord, CpuBoost, CpuBoostMode, Readback};

use super::full_gaming::BeforeFullGaming;
use super::{CoolingControl, CoolingPermit, DisableError, DisableReport};
use crate::BackendError;
use crate::power_cfg::CALL_TIMEOUT;

/// What one power plan holds. Only this crate can build one.
#[derive(Debug)]
pub struct PlanBoost {
    pub(crate) plan: String,
    pub(crate) boost: CpuBoost,
}

/// A change to a power plan. Only [`CoolingControl`] can make one.
#[derive(Debug)]
pub struct PlanWrite(pub(crate) PlanAction);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PlanAction {
    Set {
        plan: String,
        supply: Supply,
        code: u32,
    },
    /// Makes the active plan's stored values take effect.
    Activate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Supply {
    PluggedIn,
    Battery,
}

impl Supply {
    pub(super) const BOTH: [Self; 2] = [Self::PluggedIn, Self::Battery];

    pub(crate) fn of(self, boost: CpuBoost) -> u32 {
        match self {
            Self::PluggedIn => boost.plugged_in,
            Self::Battery => boost.on_battery,
        }
    }
}

/// The values from before this session, by power plan.
#[derive(Debug, Default, Clone)]
pub(super) struct BoostMemory {
    pub(super) plans: BoostRecord,
    /// A value was stored and the plan not activated since.
    pub(super) unapplied: bool,
    /// A value was left alone and no report has said so yet.
    pub(super) left: bool,
    pub(super) full_gaming: Option<BeforeFullGaming>,
}

impl BoostMemory {
    /// Call before writing `new` over `current`.
    pub(super) fn remember(&mut self, plan: &str, supply: Supply, current: u32, new: u32) {
        let fresh = || BoostChange {
            original: current,
            written: BTreeSet::new(),
        };
        let slots = self.plans.entry(plan.to_owned()).or_default();
        let original = slots[supply as usize].get_or_insert_with(fresh);
        // A value from elsewhere is the one to return to now.
        if current != original.original && !original.written.contains(&current) {
            *original = fresh();
        }
        original.written.insert(new);
        self.unapplied = true;
    }
}

impl CoolingControl {
    /// Sets the boost mode of the active power plan. Turning control off puts
    /// the old values back. `powercfg` can be slow, so the session's lock is
    /// not held while it runs: fan writes and stops go on.
    pub fn set_cpu_boost_mode(
        &self,
        permit: &CoolingPermit,
        plugged_in: CpuBoostMode,
        on_battery: CpuBoostMode,
    ) -> Result<Readback<CpuBoost>, BackendError> {
        // Held for the whole call, so that a restore waits for it.
        let mut memory = self.boost_memory();
        self.require_permit(permit)?;
        let before = self.backend.plan_boost(None)?;
        let wanted = CpuBoost {
            plugged_in: plugged_in.code().into(),
            on_battery: on_battery.code().into(),
        };
        self.write_boost(permit, &mut memory, &before, wanted)
    }

    /// Records the old values, writes `wanted` over `before` and reads it back.
    pub(super) fn write_boost(
        &self,
        permit: &CoolingPermit,
        memory: &mut BoostMemory,
        before: &PlanBoost,
        wanted: CpuBoost,
    ) -> Result<Readback<CpuBoost>, BackendError> {
        self.remember_and_record(memory, before, wanted)?;
        for supply in Supply::BOTH {
            let new = supply.of(wanted);
            if supply.of(before.boost) == new {
                continue;
            }
            // Control may have been turned off while powercfg ran.
            self.require_permit(permit)?;
            self.write_plan(PlanAction::Set {
                plan: before.plan.clone(),
                supply,
                code: new,
            })?;
        }
        if memory.unapplied {
            self.require_permit(permit)?;
            self.write_plan(PlanAction::Activate)?;
            memory.unapplied = false;
        }
        Ok(match self.backend.plan_boost(Some(&before.plan)) {
            Ok(after) if after.boost == wanted => Readback::Confirmed(after.boost),
            Ok(after) => Readback::Differs(after.boost),
            Err(_) => Readback::Unknown,
        })
    }

    /// The CPU step of turning control off, after the fans, which matter
    /// more. `cooling` is how the fan step went, and its error comes first.
    /// Call it without the state lock: a boost write holds the boost lock and
    /// takes the state lock to check its permit.
    pub(super) fn finish_disable(
        &self,
        cooling: Result<DisableReport, DisableError>,
    ) -> Result<DisableReport, DisableError> {
        let fans = cooling.clone();
        // A panic here must not lose how the fans went.
        catch_unwind(AssertUnwindSafe(|| self.restore_boost_after(cooling)))
            .unwrap_or_else(|_| fans.and(Err(DisableError::CpuBoostNotRestored)))
    }

    fn restore_boost_after(
        &self,
        cooling: Result<DisableReport, DisableError>,
    ) -> Result<DisableReport, DisableError> {
        let mut memory = self.boost_memory();
        // A session enabled meanwhile puts these back when it ends.
        if self.has_session() {
            return cooling;
        }
        // The values from before the session cover the one from before this.
        memory.full_gaming = None;
        let plans: Vec<String> = memory.plans.keys().cloned().collect();
        let boost = self.restore_cpu_boost(&mut memory);
        if boost.is_ok() {
            self.forget_recorded(&plans);
        }
        let mut report = cooling?;
        boost.map_err(|()| DisableError::CpuBoostNotRestored)?;
        report.cpu_boost_left = std::mem::take(&mut memory.left);
        Ok(report)
    }

    /// Puts back every value that is still one this session wrote. After an
    /// error what is left to do is kept for another try.
    fn restore_cpu_boost(&self, memory: &mut BoostMemory) -> Result<(), ()> {
        let BoostMemory {
            plans,
            unapplied,
            left,
            ..
        } = memory;
        let mut failed = false;
        let mut stalled = false;
        // No call starts after this.
        let deadline = Instant::now() + CALL_TIMEOUT;
        'plans: for (plan, slots) in plans.iter_mut() {
            for supply in Supply::BOTH {
                let slot = &mut slots[supply as usize];
                let Some(original) = slot else {
                    continue;
                };
                match self.restore_value(plan, supply, original, unapplied, deadline) {
                    Ok(restored) => {
                        *left |= !restored;
                        *slot = None;
                    }
                    Err(error) => {
                        failed = true;
                        // The fans may be waiting for another try.
                        stalled = matches!(error, BackendError::Busy | BackendError::Process(_));
                        if stalled {
                            break 'plans;
                        }
                    }
                }
            }
        }
        plans.retain(|_, slots| slots.iter().any(Option::is_some));
        if *unapplied && !stalled {
            stalled = Instant::now() >= deadline;
            failed |= stalled;
        }
        if *unapplied && !stalled {
            match self.write_plan(PlanAction::Activate) {
                Ok(()) => *unapplied = false,
                Err(_) => failed = true,
            }
        }
        if failed { Err(()) } else { Ok(()) }
    }

    /// `Ok(false)` means something else changed the value, which is left alone.
    fn restore_value(
        &self,
        plan: &str,
        supply: Supply,
        original: &BoostChange,
        unapplied: &mut bool,
        deadline: Instant,
    ) -> Result<bool, BackendError> {
        let in_time = || {
            (Instant::now() < deadline)
                .then_some(())
                .ok_or(BackendError::Busy)
        };
        let read = || in_time().and_then(|()| self.backend.plan_boost(Some(plan)));
        let current = supply.of(read()?.boost);
        if current == original.original {
            return Ok(true);
        }
        if !original.written.contains(&current) {
            return Ok(false);
        }
        in_time()?;
        *unapplied = true;
        self.write_plan(PlanAction::Set {
            plan: plan.to_owned(),
            supply,
            code: original.original,
        })?;
        if supply.of(read()?.boost) != original.original {
            return Err(BackendError::Rejected);
        }
        Ok(true)
    }

    pub(super) fn require_permit(&self, permit: &CoolingPermit) -> Result<(), BackendError> {
        self.state().changes(permit).map(drop)
    }

    pub(super) fn boost_memory(&self) -> MutexGuard<'_, BoostMemory> {
        // What is remembered stays usable if a holder panicked.
        self.cpu_boost
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn write_plan(&self, action: PlanAction) -> Result<(), BackendError> {
        self.backend.write_plan(&PlanWrite(action))
    }
}
