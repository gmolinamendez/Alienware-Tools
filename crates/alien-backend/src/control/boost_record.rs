//! The old boost values on disk, so that a crash does not lose them. A value
//! counts only while the plan still holds one the app wrote over it.

use std::sync::Arc;

use alien_core::{BoostChange, BoostRecord, BoostReturn, CpuBoost, Readback};

use super::cpu_boost::{BoostMemory, PlanAction, PlanBoost, Supply};
use super::{CoolingControl, CoolingPermit};
use crate::BackendError;

/// Where the record is kept.
pub trait BoostKeeper: Send + Sync {
    /// `None` if there is none, or it cannot be read.
    fn load(&self) -> Option<BoostRecord>;
    fn save(&self, record: &BoostRecord) -> Result<(), BackendError>;
    fn delete(&self);
}

/// Whether `boost` still holds a value the app wrote over the old one.
fn is_ours(change: &BoostChange, supply: Supply, boost: CpuBoost) -> bool {
    let current = supply.of(boost);
    current != change.original && change.written.contains(&current)
}

/// Drops what no longer holds in `boost`.
fn keep_ours(slots: &mut [Option<BoostChange>; 2], boost: CpuBoost) {
    for (supply, slot) in Supply::BOTH.into_iter().zip(slots) {
        if slot
            .as_ref()
            .is_some_and(|change| !is_ours(change, supply, boost))
        {
            *slot = None;
        }
    }
}

impl CoolingControl {
    /// Only the first keeper is kept. Without one nothing is recorded.
    pub fn keep_boost_record(&self, keeper: Arc<dyn BoostKeeper>) {
        // Refused only if one is set already.
        let _ = self.keeper.set(keeper);
    }

    /// Saves what the coming write changes, and only then remembers it. A
    /// record from a run that crashed keeps its older originals.
    pub(super) fn remember_and_record(
        &self,
        memory: &mut BoostMemory,
        before: &PlanBoost,
        wanted: CpuBoost,
    ) -> Result<(), BackendError> {
        let changed = |supply: &Supply| supply.of(before.boost) != supply.of(wanted);
        if !Supply::BOTH.iter().any(changed) {
            return Ok(());
        }
        let mut record = self.recorded();
        let mut next = memory.clone();
        if let Some(mut old) = record.remove(&before.plan) {
            keep_ours(&mut old, before.boost);
            let slots = next.plans.entry(before.plan.clone()).or_default();
            for (slot, old) in slots.iter_mut().zip(old) {
                *slot = slot.take().or(old);
            }
        }
        for supply in Supply::BOTH.into_iter().filter(changed) {
            let (current, new) = (supply.of(before.boost), supply.of(wanted));
            next.remember(&before.plan, supply, current, new);
        }
        record.extend(next.plans.clone());
        if let Some(keeper) = self.keeper.get() {
            keeper.save(&record)?;
        }
        *memory = next;
        Ok(())
    }

    /// What would be put back in the active plan, if it still holds a boost
    /// mode that an earlier run set and never put back. Writes nothing to the computer. Drops from the
    /// record what was changed since. Other plans are looked at only once
    /// they are active, so this runs the tool once at most.
    pub fn unrestored_boost(&self) -> Option<BoostReturn> {
        let memory = self.boost_memory();
        // What this run changed is put back when control is turned off.
        if !memory.plans.is_empty() {
            return None;
        }
        let mut record = self.recorded();
        if record.is_empty() {
            return None;
        }
        let active = self.backend.plan_boost(None).ok()?;
        let slots = record.get_mut(&active.plan)?;
        let before = slots.clone();
        keep_ours(slots, active.boost);
        let left = slots.iter().any(Option::is_some);
        let [plugged_in, on_battery] = slots
            .each_ref()
            .map(|slot| slot.as_ref().map(|change| change.original));
        if *slots != before {
            if !left {
                record.remove(&active.plan);
            }
            self.store_record(&record);
        }
        left.then_some(BoostReturn {
            plugged_in,
            on_battery,
        })
    }

    /// Puts back what an earlier run changed in the active plan. `None` if
    /// there is nothing left to put back there, and nothing was written.
    pub fn restore_unrestored_boost(
        &self,
        permit: &CoolingPermit,
    ) -> Result<Option<Readback<CpuBoost>>, BackendError> {
        let mut memory = self.boost_memory();
        self.require_permit(permit)?;
        if !memory.plans.is_empty() {
            return Ok(None);
        }
        let active = self.backend.plan_boost(None)?;
        let Some(mut slots) = self.recorded().remove(&active.plan) else {
            return Ok(None);
        };
        keep_ours(&mut slots, active.boost);
        if slots.iter().all(Option::is_none) {
            return Ok(None);
        }
        let mut wanted = active.boost;
        for (supply, change) in Supply::BOTH.into_iter().zip(&slots) {
            let Some(change) = change else {
                continue;
            };
            self.require_permit(permit)?;
            // Turning control off activates a value left stored by a failure.
            memory.unapplied = true;
            self.write_plan(PlanAction::Set {
                plan: active.plan.clone(),
                supply,
                code: change.original,
            })?;
            match supply {
                Supply::PluggedIn => wanted.plugged_in = change.original,
                Supply::Battery => wanted.on_battery = change.original,
            }
        }
        if memory.unapplied {
            self.require_permit(permit)?;
            self.write_plan(PlanAction::Activate)?;
            memory.unapplied = false;
        }
        // A failed read says nothing about the writes, so it is no error.
        Ok(Some(match self.backend.plan_boost(Some(&active.plan)) {
            Ok(after) if after.boost == wanted => {
                self.forget_recorded(&[active.plan]);
                Readback::Confirmed(after.boost)
            }
            Ok(after) => Readback::Differs(after.boost),
            Err(_) => Readback::Unknown,
        }))
    }

    /// Takes plans whose values are back out of the record.
    pub(super) fn forget_recorded(&self, plans: &[String]) {
        if plans.is_empty() {
            return;
        }
        let mut record = self.recorded();
        record.retain(|plan, _| !plans.contains(plan));
        self.store_record(&record);
    }

    fn recorded(&self) -> BoostRecord {
        let keeper = self.keeper.get();
        keeper.and_then(|keeper| keeper.load()).unwrap_or_default()
    }

    /// After a restore or a check, where a record that could not be updated
    /// does no harm: its values no longer match.
    fn store_record(&self, record: &BoostRecord) {
        let Some(keeper) = self.keeper.get() else {
            return;
        };
        if record.is_empty() {
            keeper.delete();
        } else {
            let _ = keeper.save(record);
        }
    }
}
