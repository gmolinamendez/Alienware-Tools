//! Keeps the fans on their curves while this app holds manual mode.
//!
//! [`step`] decides what to do from one reading, without clocks or threads.
//! [`runner`] is the thread that reads, asks it, and writes.

pub(super) mod ending;
mod leaving;
mod requests;
pub(super) mod runner;
pub(super) mod step;

use alien_core::FanCurve;

pub use runner::{FanLoop, LoopEvent, LoopReport, LoopSettings, Restore, StartError, StopRequest};

/// One sensor driving one fan. Sensors are identified by position.
#[derive(Debug, Clone)]
pub struct SensorCurve {
    pub sensor: usize,
    pub curve: FanCurve,
}

/// The curves of every fan, in fan order.
#[derive(Debug, Clone)]
pub struct FanPlan(Vec<Vec<SensorCurve>>);

impl FanPlan {
    /// `None` if there are no fans, or a fan has no curve: in manual mode
    /// nothing else would drive it.
    pub fn new(fans: Vec<Vec<SensorCurve>>) -> Option<Self> {
        let complete = !fans.is_empty() && fans.iter().all(|curves| !curves.is_empty());
        complete.then_some(Self(fans))
    }

    pub(super) fn fans(&self) -> &[Vec<SensorCurve>] {
        &self.0
    }

    /// The sensors that drive a fan.
    pub(super) fn sensors(&self) -> impl Iterator<Item = usize> {
        self.0.iter().flatten().map(|entry| entry.sensor)
    }

    /// Whether the plan suits a machine with these counts.
    pub(super) fn fits(&self, fan_count: usize, sensor_count: usize) -> bool {
        self.0.len() == fan_count
            && self
                .0
                .iter()
                .flatten()
                .all(|entry| entry.sensor < sensor_count)
    }
}

/// Why a loop ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopExit {
    Requested(StopRequest),
    /// The readings needed were missing too many times in a row.
    ReadFailed,
    /// Fan boost writes did not take, or did not stay, too many times in a row.
    WriteFailed,
    /// The machine is no longer in manual mode, so someone else chose a mode.
    ModeChanged,
    GModeOn,
    /// The fan or sensor list changed, so positions can no longer be trusted.
    HardwareChanged,
    /// The permit stopped being valid.
    Revoked,
    /// The user chose the power state at this index instead of the curves.
    PowerMode(usize),
    Panicked,
}
