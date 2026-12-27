//! The CPU boost mode: writing it, and putting the old values back.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

use alien_core::{CpuBoost, CpuBoostMode, Readback};

use super::{CoolingControl, CoolingPermit};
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
    const BOTH: [Self; 2] = [Self::PluggedIn, Self::Battery];

    pub(crate) fn of(self, boost: CpuBoost) -> u32 {
        match self {
            Self::PluggedIn => boost.plugged_in,
            Self::Battery => boost.on_battery,
        }
    }
}

/// One value this session changed.
#[derive(Debug)]
struct Original {
    value: u32,
    /// Everything this session wrote over it.
    ours: BTreeSet<u32>,
}

/// The values from before this session, by power plan.
#[derive(Debug, Default)]
pub(super) struct BoostMemory {
    plans: BTreeMap<String, [Option<Original>; 2]>,
    /// A value was stored and the plan not activated since.
    unapplied: bool,
    /// A value was left alone and no report has said so yet.
    pub(super) left: bool,
}

impl BoostMemory {
    /// Call before writing `new` over `current`.
    fn remember(&mut self, plan: &str, supply: Supply, current: u32, new: u32) {
        let fresh = || Original {
            value: current,
            ours: BTreeSet::new(),
        };
        let slots = self.plans.entry(plan.to_owned()).or_default();
        let original = slots[supply as usize].get_or_insert_with(fresh);
        // A value from elsewhere is the one to return to now.
        if current != original.value && !original.ours.contains(&current) {
            *original = fresh();
        }
        original.ours.insert(new);
        self.unapplied = true;
    }
}

impl CoolingControl {
    /// Sets the boost mode of the active power plan. Turning control off puts
    /// the old values back.
    pub fn set_cpu_boost_mode(
        &self,
        permit: &CoolingPermit,
        plugged_in: CpuBoostMode,
        on_battery: CpuBoostMode,
    ) -> Result<Readback<CpuBoost>, BackendError> {
        let mut state = self.state();
        state.changes(permit)?;
        let before = self.backend.plan_boost(None)?;
        let wanted = CpuBoost {
            plugged_in: plugged_in.code().into(),
            on_battery: on_battery.code().into(),
        };
        for supply in Supply::BOTH {
            let (current, new) = (supply.of(before.boost), supply.of(wanted));
            if current == new {
                continue;
            }
            state.cpu_boost.remember(&before.plan, supply, current, new);
            self.write_plan(PlanAction::Set {
                plan: before.plan.clone(),
                supply,
                code: new,
            })?;
        }
        if state.cpu_boost.unapplied {
            self.write_plan(PlanAction::Activate)?;
            state.cpu_boost.unapplied = false;
        }
        Ok(match self.backend.plan_boost(Some(&before.plan)) {
            Ok(after) if after.boost == wanted => Readback::Confirmed(after.boost),
            Ok(after) => Readback::Differs(after.boost),
            Err(_) => Readback::Unknown,
        })
    }

    /// Puts back every value that is still one this session wrote. After an
    /// error what is left to do is kept for another try.
    pub(super) fn restore_cpu_boost(&self, memory: &mut BoostMemory) -> Result<(), ()> {
        let BoostMemory {
            plans,
            unapplied,
            left,
        } = memory;
        let mut failed = false;
        let mut stalled = false;
        // No call starts after this, so the step ends within one more timeout.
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
        original: &Original,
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
        if current == original.value {
            return Ok(true);
        }
        if !original.ours.contains(&current) {
            return Ok(false);
        }
        in_time()?;
        *unapplied = true;
        self.write_plan(PlanAction::Set {
            plan: plan.to_owned(),
            supply,
            code: original.value,
        })?;
        if supply.of(read()?.boost) != original.value {
            return Err(BackendError::Rejected);
        }
        Ok(true)
    }

    fn write_plan(&self, action: PlanAction) -> Result<(), BackendError> {
        self.backend.write_plan(&PlanWrite(action))
    }
}
