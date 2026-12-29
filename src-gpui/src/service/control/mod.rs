//! What pages see of cooling control. A page asks with
//! [`Request`](super::Request) and reads [`Control`] from
//! [`Service::control`](super::Service::control).

mod driver;
pub(super) mod messages;
pub(super) mod other_apps;
mod outcome;
mod plan;
mod session;

use std::collections::BTreeMap;

use alien_backend::{BackendError, DisableError, DisableReport, LoopExit, codes_on_start};
use alien_core::{BoostReturn, CpuBoost, PowerMode, SavedCurve, ThermalSnapshot};

use super::{PartResult, Service};
pub(super) use driver::Driver;
pub use outcome::{CurveRefusal, LastWrite, Setting, WriteOutcome};
pub(super) use session::{Operation, Tuning};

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

impl Service {
    /// Whether there is a normal mode to go back to, or there will be once
    /// control is turned on. For a page to offer what needs one. With control
    /// off it is a forecast: the return mode itself comes only from the read
    /// made when control is turned on.
    pub fn way_back_known(&self) -> bool {
        if self.control.enabled {
            return self.control.return_mode.is_some();
        }
        if self.old_reading_age().is_some() {
            return false;
        }
        let snapshot = self.telemetry.snapshot();
        let present = snapshot.and_then(|read| read.power_mode.as_ref());
        let Some(present) = present.map(|mode| mode.raw) else {
            return false;
        };
        if !PowerMode::is_normal(present) {
            return false;
        }
        self.control
            .mode_codes
            .values()
            .any(|&code| code == present)
    }

    /// Until control was on once, the codes are those saved for this machine
    /// or measured for its model. It needs the number of power states, which
    /// the first reading brings.
    pub(super) fn expect_codes(&mut self) {
        if self.control.modes_seeded {
            return;
        }
        let capabilities = self.telemetry.capabilities();
        let Some((machine, capabilities)) = self.driver.machine().zip(capabilities) else {
            return;
        };
        let saved = self.config.config().remembered_modes.as_ref();
        self.control.mode_codes = codes_on_start(machine, capabilities.power_state_count, saved);
    }
}

/// Why `curves` could not be started on what `snapshot` shows.
pub(super) fn curve_refusal(
    curves: &[SavedCurve],
    snapshot: &ThermalSnapshot,
) -> Option<CurveRefusal> {
    plan::plan(curves, Some(snapshot)).err()
}

#[derive(Debug, Default)]
pub struct Control {
    phase: Phase,
    in_flight: bool,
    /// Control is being ended for a sleep or a quit and has not reported back.
    ending: bool,
    curves_running: bool,
    /// Set once the running curves are confirmed: whether they hold every fan
    /// at full. `None` while nothing is confirmed about them.
    full_fans: Option<bool>,
    return_mode: Option<u8>,
    start_problem: Option<String>,
    disable_result: Option<Result<DisableReport, DisableError>>,
    /// Of the power mode or the curves, which the pages report together. Each
    /// other setting has its own slot, so that it cannot hide this one.
    last_write: Option<LastWrite>,
    /// How the writes of the latest Full Gaming went, until the service
    /// takes them.
    full_gaming: Option<(PartResult, PartResult)>,
    g_mode_problem: Option<String>,
    tcc_write: Option<LastWrite>,
    xmp_write: Option<LastWrite>,
    boost_write: Option<LastWrite>,
    tcc_range: Option<(u8, u8)>,
    /// An old app was running when the loop ended.
    old_app_running: bool,
    curves_stopped: Option<LoopExit>,
    /// The normal mode code each power state is known to lead to.
    mode_codes: BTreeMap<usize, u8>,
    /// Control was on before, so `mode_codes` holds all that is known.
    modes_seeded: bool,
    /// A session holds control, so writes are allowed.
    enabled: bool,
    guarded: bool,
    /// Manual mode could not be left. Holds whether the fans are at full.
    stuck: Option<Option<bool>>,
    /// The app last left the machine in a normal power mode, control on.
    expects_normal: bool,
    /// Manual mode was read although the app did not set it.
    manual_not_ours: bool,
    /// How many reports said the app wrote the mode. A reading started before
    /// the latest of them says nothing about the machine now.
    mode_writes: u64,
    /// A CPU boost write runs, beside whatever [`in_flight`](Self::in_flight)
    /// says.
    boost_writing: bool,
    boost_reading: bool,
    /// Asked for while it could not be read.
    boost_wanted: bool,
    cpu_boost: Option<Result<CpuBoost, BackendError>>,
    boost_unrestored: Option<BoostReturn>,
}

impl Control {
    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Whether the temperature limit and the memory profile can be written:
    /// only if overclocking controls were on when control was turned on.
    pub fn guarded_writes(&self) -> bool {
        self.guarded
    }

    /// Whether a request is being carried out. It can take minutes.
    pub fn in_flight(&self) -> bool {
        self.in_flight
    }

    /// Whether a CPU boost write runs. Turning control off stays possible.
    pub fn boost_writing(&self) -> bool {
        self.boost_writing
    }

    /// The CPU boost mode as last read, once it was asked for with
    /// [`ReadCpuBoost`](super::Request).
    pub fn cpu_boost(&self) -> Option<&Result<CpuBoost, BackendError>> {
        self.cpu_boost.as_ref()
    }

    /// Whether, when last read, the active power plan still held a boost mode
    /// that an earlier run set and never put back.
    pub fn boost_unrestored(&self) -> Option<BoostReturn> {
        self.boost_unrestored
    }

    /// Whether the app is holding the fans on curves.
    pub fn curves_running(&self) -> bool {
        self.curves_running
    }

    /// The mode code the power state at `index` leads to, as read back on this
    /// machine or measured for its model. Nothing is guessed.
    pub fn mode_code(&self, index: usize) -> Option<u8> {
        self.mode_codes.get(&index).copied()
    }

    /// Whether the computer has confirmed the curves now asked of it.
    pub fn curves_confirmed(&self) -> bool {
        self.curves_running && self.full_fans.is_some()
    }

    /// Whether the running curves hold every fan at full.
    pub fn fans_at_full(&self) -> bool {
        self.curves_running && self.full_fans == Some(true)
    }

    /// Why the curves stopped by themselves, which also turned control off.
    pub fn curves_stopped(&self) -> Option<LoopExit> {
        self.curves_stopped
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

    /// Whether manual fan mode may still be on although control is not.
    pub(super) fn may_be_manual(&self) -> bool {
        matches!(self.phase, Phase::StuckInManual { .. })
            || matches!(
                self.disable_result,
                Some(Err(DisableError::ManualModeNotOurs { .. }))
            )
    }

    pub(super) fn forget_last_write(&mut self) {
        self.last_write = None;
    }

    /// A boost mode that failed is about an earlier action. Only a new one
    /// forgets it: between the steps of one action it still has to be said.
    pub(super) fn forget_boost_failure(&mut self) {
        self.boost_write
            .take_if(|write| !matches!(write.outcome, WriteOutcome::Confirmed));
    }

    pub(super) fn dismiss(&mut self) {
        if std::mem::take(&mut self.manual_not_ours) {
            self.expects_normal = false;
        }
        self.disable_result = None;
        self.curves_stopped = None;
    }

    /// What the app itself just did decides which mode to expect.
    fn expect_mode(&mut self, report: &session::Report) {
        let wrote_mode = report.leaving
            || report.full_gaming.is_some()
            || report.plan.is_some()
            || report.disabled.is_some()
            || matches!(
                &report.write,
                Some(write) if write.setting == Setting::PowerMode
                    && !matches!(write.outcome, WriteOutcome::NotStarted(_))
            );
        if wrote_mode {
            self.mode_writes += 1;
            self.expects_normal = false;
            self.manual_not_ours = false;
        }
        if report.normal_mode.is_some() {
            self.expects_normal = true;
        }
    }

    pub(super) fn mode_writes(&self) -> u64 {
        self.mode_writes
    }

    /// A reading taken while no loop runs can show that another program set
    /// manual mode. Nothing watches the fans then.
    pub(super) fn notice_mode(&mut self, mode: u8) {
        self.manual_not_ours = self.enabled
            && self.expects_normal
            && !self.curves_running
            && !self.in_flight
            && mode == PowerMode::MANUAL_RAW;
    }

    #[cfg(test)]
    pub(super) fn after_disable(error: DisableError) -> Self {
        let phase = match error {
            DisableError::StillInManualMode { fans_at_full } => Phase::StuckInManual {
                fans_at_full: Some(fans_at_full),
            },
            _ => Phase::Off,
        };
        Self {
            phase,
            disable_result: Some(Err(error)),
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub(super) fn enabled_for_test() -> Self {
        Self {
            phase: Phase::On,
            ..Self::default()
        }
    }

    /// Why G-Mode could not be turned on, as far as control has asked.
    pub(super) fn g_mode_problem(&self) -> Option<&str> {
        self.g_mode_problem.as_deref()
    }

    pub(super) fn take_full_gaming(&mut self) -> Option<(PartResult, PartResult)> {
        self.full_gaming.take()
    }

    /// Of the power mode or the curves.
    pub fn last_write(&self) -> Option<&LastWrite> {
        self.last_write.as_ref()
    }

    pub fn last_write_of(&self, setting: Setting) -> Option<&LastWrite> {
        let write = match setting {
            Setting::PowerMode | Setting::Curves => &self.last_write,
            Setting::Tcc => &self.tcc_write,
            Setting::Xmp => &self.xmp_write,
            Setting::CpuBoost => &self.boost_write,
        };
        write.as_ref().filter(|write| write.setting == setting)
    }

    fn wrote(&mut self, write: LastWrite) {
        let slot = match write.setting {
            Setting::PowerMode | Setting::Curves => &mut self.last_write,
            Setting::Tcc => &mut self.tcc_write,
            Setting::Xmp => &mut self.xmp_write,
            Setting::CpuBoost => &mut self.boost_write,
        };
        *slot = Some(write);
    }

    /// The lowest and highest temperature limit, known once the tool has
    /// refused a value.
    pub fn tcc_range(&self) -> Option<(u8, u8)> {
        self.tcc_range
    }
}
