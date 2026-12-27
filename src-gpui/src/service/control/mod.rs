//! What pages see of cooling control. A page asks with
//! [`Request`](super::Request) and reads [`Control`] from
//! [`Service::control`](super::Service::control).
//!
//! Types only for now: the control requests do nothing yet, and [`Control`]
//! stays [`Phase::Off`].

mod outcome;

use alien_backend::{DisableError, DisableReport};

pub use outcome::{CurveRefusal, LastWrite, Setting, WriteOutcome};

/// Where cooling control stands. It is never enabled when the app starts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Off,
    Starting,
    On,
    Stopping,
    /// Manual fan mode could not be left, and the fans may be low. This is
    /// the most serious state.
    StuckInManual {
        /// Whether the fans are confirmed at full. `None` if that is not
        /// known.
        fans_at_full: Option<bool>,
    },
}

#[derive(Debug, Default)]
pub struct Control {
    phase: Phase,
    in_flight: bool,
    curves_running: bool,
    return_mode: Option<u8>,
    start_problem: Option<String>,
    disable_result: Option<Result<DisableReport, DisableError>>,
    last_write: Option<LastWrite>,
    tcc_range: Option<(u8, u8)>,
}

impl Control {
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Whether a request is being carried out. It can take minutes.
    pub fn in_flight(&self) -> bool {
        self.in_flight
    }

    /// Whether the app is holding the fans on curves.
    pub fn curves_running(&self) -> bool {
        self.curves_running
    }

    /// The power mode code the app goes back to. Curves are refused until
    /// there is one.
    pub fn return_mode(&self) -> Option<u8> {
        self.return_mode
    }

    /// Why the latest attempt to enable control failed.
    /// [`DisableControl`](super::Request) stays available after it.
    pub fn start_problem(&self) -> Option<&str> {
        self.start_problem.as_deref()
    }

    /// How the latest disable went, for the banner of design 6.3.
    pub fn disable_result(&self) -> Option<&Result<DisableReport, DisableError>> {
        self.disable_result.as_ref()
    }

    pub fn last_write(&self) -> Option<&LastWrite> {
        self.last_write.as_ref()
    }

    /// The lowest and highest temperature limit, known once the tool has
    /// refused a value.
    pub fn tcc_range(&self) -> Option<(u8, u8)> {
        self.tcc_range
    }
}
