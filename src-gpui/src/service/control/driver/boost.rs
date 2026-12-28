//! The CPU boost mode, in a lane of its own beside the queue: a stuck
//! `powercfg` holds up neither turning control off nor a sleep.

use std::sync::atomic::Ordering;

use alien_backend::{BackendError, CoolingControl, CoolingPermit};
use alien_core::{CpuBoostMode, Readback};
use gpui_kit::{AppContext as _, Context};

use super::locked;
use crate::service::Service;
use crate::service::control::{LastWrite, Phase, Setting, WriteOutcome};

const NOTHING_TO_PUT_BACK: &str = "The CPU boost mode or the power plan was changed since, \
                                   so nothing was put back.";

impl Service {
    pub(in crate::service) fn apply_cpu_boost(
        &mut self,
        plugged_in: CpuBoostMode,
        on_battery: CpuBoostMode,
        cx: &mut Context<Self>,
    ) {
        let write = move |control: &CoolingControl, permit: &CoolingPermit| {
            let read = control.set_cpu_boost_mode(permit, plugged_in, on_battery)?;
            Ok(match read {
                Readback::Confirmed(_) => WriteOutcome::Confirmed,
                // Two values: the page shows what is read now.
                Readback::Differs(_) | Readback::Unknown => WriteOutcome::Unconfirmed,
            })
        };
        self.write_boost(write, cx);
    }

    /// Puts back what an earlier run changed, like any other write.
    pub(in crate::service) fn restore_cpu_boost(&mut self, cx: &mut Context<Self>) {
        let write = |control: &CoolingControl, permit: &CoolingPermit| {
            Ok(match control.restore_unrestored_boost(permit)? {
                Some(Readback::Confirmed(_)) => WriteOutcome::Confirmed,
                Some(Readback::Differs(_) | Readback::Unknown) => WriteOutcome::Unconfirmed,
                None => WriteOutcome::NotStarted(NOTHING_TO_PUT_BACK.to_owned()),
            })
        };
        self.write_boost(write, cx);
    }

    /// One write at a time; another meanwhile is dropped.
    fn write_boost(
        &mut self,
        write: impl FnOnce(&CoolingControl, &CoolingPermit) -> Result<WriteOutcome, BackendError>
        + Send
        + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(session) = self.driver.session.clone() else {
            return;
        };
        if self.control.boost_writing {
            return;
        }
        if self.control.phase() != Phase::On {
            let off = BackendError::ControlOff;
            self.boost_written(WriteOutcome::Failed(off.into()));
            cx.notify();
            return;
        }
        self.control.boost_writing = true;
        let asked = self.driver.sleeps.load(Ordering::SeqCst);
        let done = cx.background_spawn(async move {
            // Held only for the checks, not for the write.
            let writer = locked(&session).boost_writer(asked)?;
            Some(match writer {
                Err(refused) => refused,
                Ok((control, permit)) => write(&control, &permit)
                    .unwrap_or_else(|error| WriteOutcome::Failed(error.into())),
            })
        });
        cx.spawn(async move |service, cx| {
            let outcome = done.await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| {
                service.control.boost_writing = false;
                // A sleep since then has ended control, which says enough.
                let overtaken = asked != service.driver.sleeps.load(Ordering::SeqCst);
                if let Some(outcome) = outcome.filter(|_| !overtaken) {
                    service.boost_written(outcome);
                }
                service.reread_cpu_boost(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn boost_written(&mut self, outcome: WriteOutcome) {
        self.control.wrote(LastWrite {
            setting: Setting::CpuBoost,
            outcome,
        });
    }

    /// After something that changes the value: only if it was ever asked for.
    pub(in crate::service) fn reread_cpu_boost(&mut self, cx: &mut Context<Self>) {
        let control = &self.control;
        if control.cpu_boost.is_some() || control.boost_wanted || control.boost_reading {
            self.read_cpu_boost(cx);
        }
    }

    /// Never polled. Waits while something may be changing the value.
    pub(in crate::service) fn read_cpu_boost(&mut self, cx: &mut Context<Self>) {
        let control = &mut self.control;
        let changing = control.boost_writing || control.phase() == Phase::Stopping;
        control.boost_wanted = control.boost_reading || changing;
        if control.boost_wanted {
            return;
        }
        control.boost_reading = true;
        let backend = self.backend.clone();
        // Only the single copy: another one's record is not from a crash.
        let cooling = self.driver.cooling().filter(|_| self.driver.single_copy);
        let cooling = cooling.cloned();
        let read = cx.background_spawn(async move {
            let unrestored = cooling.is_some_and(|control| control.has_unrestored_boost());
            (backend.cpu_boost(), unrestored)
        });
        cx.spawn(async move |service, cx| {
            let (boost, unrestored) = read.await;
            // Fails only if the service is gone.
            let _ = service.update(cx, |service, cx| {
                service.control.boost_reading = false;
                service.control.cpu_boost = Some(boost);
                service.control.boost_unrestored = unrestored;
                if service.control.boost_wanted {
                    service.read_cpu_boost(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}
