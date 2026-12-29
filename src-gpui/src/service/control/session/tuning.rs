//! The writes beside the fans: temperature limit, XMP profile and CPU boost.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use alien_backend::{BackendError, CoolingControl, CoolingPermit};
use alien_core::{Readback, XmpProfile};

use super::{Report, Session, failed};
use crate::service::control::{LastWrite, Setting, WriteOutcome};

/// Control was enabled while overclocking controls were off.
const ENABLE_AGAIN: &str = "Turn control off and on again first";

/// One of the guarded values, as its own dialog named it.
#[derive(Debug, Clone, Copy)]
pub(in crate::service) enum Tuning {
    Tcc(u8),
    Xmp(XmpProfile),
}

/// What a CPU boost write needs, so that it can run without the session.
pub(in crate::service::control) type BoostWriter = (Arc<CoolingControl>, Arc<CoolingPermit>);

impl Session {
    pub(super) fn tune(&mut self, tuning: Tuning, report: &mut Report) {
        let setting = match tuning {
            Tuning::Tcc(_) => Setting::Tcc,
            Tuning::Xmp(_) => Setting::Xmp,
        };
        report.write = Some(LastWrite {
            setting,
            outcome: self.write_tuning(tuning),
        });
    }

    fn write_tuning(&self, tuning: Tuning) -> WriteOutcome {
        let Some(permit) = &self.permit else {
            return failed(BackendError::ControlOff);
        };
        if let Some(refused) = self.held_back() {
            return refused;
        }
        let Some(confirmer) = &self.confirmer else {
            return WriteOutcome::NotStarted(ENABLE_AGAIN.to_owned());
        };
        let written = match tuning {
            Tuning::Tcc(celsius) => self.control.set_tcc(permit, confirmer.confirm_tcc(celsius)),
            Tuning::Xmp(profile) => self.control.set_xmp(permit, confirmer.confirm_xmp(profile)),
        };
        match written {
            Ok(Readback::Confirmed(_)) => WriteOutcome::Confirmed,
            Ok(Readback::Differs(value)) => WriteOutcome::Differs(value),
            Ok(Readback::Unknown) => WriteOutcome::Unconfirmed,
            Err(error) => failed(error),
        }
    }

    /// Checks what a CPU boost write needs. `None` if a sleep has overtaken
    /// the request. The write itself must not hold the session: `powercfg`
    /// can be slow, and the fans have to be given back meanwhile.
    pub(in crate::service::control) fn boost_writer(
        &self,
        asked: u64,
    ) -> Option<Result<BoostWriter, WriteOutcome>> {
        if asked != self.sleeps.load(Ordering::SeqCst) {
            return None;
        }
        let Some(permit) = &self.permit else {
            return Some(Err(failed(BackendError::ControlOff)));
        };
        if let Some(refused) = self.held_back() {
            return Some(Err(refused));
        }
        Some(Ok((self.cooling(), Arc::clone(permit))))
    }
}
