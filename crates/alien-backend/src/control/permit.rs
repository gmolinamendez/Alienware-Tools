//! Who may write. See [`CoolingControl::enable`](super::CoolingControl::enable).

use std::sync::atomic::{AtomicU64, Ordering};

use alien_core::XmpProfile;

/// Shared by all controls, so a permit never matches another control.
static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

pub(super) fn new_session(overclocking: bool) -> (CoolingPermit, Option<OverclockingConfirmer>) {
    let session = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
    let confirmer = overclocking.then_some(OverclockingConfirmer { session });
    (CoolingPermit { session }, confirmer)
}

/// Allows cooling writes until control is disabled. Holding it is not enough
/// for TCC or XMP, so it is safe to hand to automatic paths.
#[derive(Debug)]
pub struct CoolingPermit {
    pub(super) session: u64,
}

/// Makes the one-time confirmations for TCC and XMP. Give it only to the
/// confirmation dialog. The types cannot prove that a person clicked.
#[derive(Debug)]
pub struct OverclockingConfirmer {
    pub(super) session: u64,
}

impl OverclockingConfirmer {
    pub fn confirm_tcc(&self, celsius: u8) -> TccConfirmation {
        TccConfirmation {
            session: self.session,
            celsius,
        }
    }

    pub fn confirm_xmp(&self, profile: XmpProfile) -> XmpConfirmation {
        XmpConfirmation {
            session: self.session,
            profile,
        }
    }
}

/// The user agreed to set the TCC limit to this value, once.
#[derive(Debug)]
pub struct TccConfirmation {
    pub(super) session: u64,
    pub(super) celsius: u8,
}

/// The user agreed to select this XMP profile, once.
#[derive(Debug)]
pub struct XmpConfirmation {
    pub(super) session: u64,
    pub(super) profile: XmpProfile,
}
