//! Full Gaming: G-Mode on, which runs the fans itself, and CPU boost
//! Aggressive while plugged in. Any other choice, or turning control off,
//! leaves it again. Whether it is on is only what is read back: the snapshot
//! reports G-Mode on.

use super::{PartResult, Service};

/// The app cannot read the power source, so this is always said.
pub const FULL_GAMING_CPU_NOTE: &str = "The CPU part works only when the computer is plugged in.";

/// How the latest Full Gaming press went, part by part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullGaming {
    /// Ending the running curves. `Nothing` if none ran.
    pub curves: PartResult,
    pub cpu_boost: PartResult,
    pub g_mode: PartResult,
}

#[derive(Debug, Default)]
pub(super) struct FullGamingState {
    running: bool,
    last: Option<FullGaming>,
}

impl Service {
    /// Why Full Gaming is not offered, in plain words. `None` while it is.
    pub fn full_gaming_refusal(&self) -> Option<&str> {
        Some("Full Gaming is not ready yet.")
    }

    /// Full Gaming was asked for and its parts are still on their way.
    pub fn full_gaming_running(&self) -> bool {
        self.full_gaming.running
    }

    pub fn last_full_gaming(&self) -> Option<&FullGaming> {
        self.full_gaming.last.as_ref()
    }
}
