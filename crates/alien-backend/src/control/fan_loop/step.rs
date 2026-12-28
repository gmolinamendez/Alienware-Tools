//! The decision: from one reading, the curves and what happened before, what
//! to do now.

use std::collections::VecDeque;
use std::time::Duration;

use alien_core::{Percent, PowerMode, ThermalSnapshot, highest_boost};

use super::{FanPlan, LoopExit};
use crate::control::session::boosts_match;

/// At or above this reading from any sensor, every fan goes to full. It is
/// below the usual 100 degree CPU limit and near where a laptop GPU slows
/// itself down. Not yet confirmed on hardware.
pub(crate) const HARD_LIMIT_CELSIUS: f32 = 90.0;

/// Steps in a row with a missing reading before manual mode is left. One
/// glitch is tolerated.
pub(crate) const MAX_BAD_READS: u8 = 3;

/// Writes in a row that did not take.
pub(crate) const MAX_BAD_WRITES: u8 = 3;

/// Confirmed writes found changed again, within the last
/// [`OVERRIDE_WINDOW`] steps. One or two can be a single outside change. A
/// program that writes about as often as every 10 steps reaches three.
pub(crate) const MAX_OVERRIDES: u32 = 3;
pub(crate) const OVERRIDE_WINDOW: u32 = 20;

/// A fan is given the highest target of this many steps, so it rises at once
/// and falls only when every recent reading asks for less.
const HELD_STEPS: usize = 3;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Keep,
    /// One value per fan.
    Write(Vec<Percent>),
    Leave(LoopExit),
}

#[derive(Debug, Default)]
pub(crate) struct LoopState {
    plans_taken: u32,
    /// The longest time allowed without a good reading.
    max_reading_gap: Duration,
    since_good_reading: Duration,
    /// One bit per step, newest lowest: the last write had been changed.
    overrides: u32,
    sensor_names: Option<Vec<String>>,
    /// The latest targets of each fan.
    recent: Vec<VecDeque<u8>>,
    /// What each fan should be at, as of the last step.
    wanted: Option<Vec<u8>>,
    /// The last confirmed write.
    written: Option<Vec<u8>>,
    bad_reads: u8,
    bad_writes: u8,
    saw_manual_mode: bool,
}

impl LoopState {
    /// Counts the curves taken over while running.
    pub(crate) fn plan_taken(&mut self) {
        self.plans_taken = self.plans_taken.saturating_add(1);
    }

    pub(crate) fn plans_taken(&self) -> u32 {
        self.plans_taken
    }

    pub(crate) fn new(max_reading_gap: Duration) -> Self {
        Self {
            plans_taken: 0,
            max_reading_gap,
            ..Self::default()
        }
    }

    /// `None` means the whole reading failed. `elapsed` is the time since the
    /// previous step's reading arrived, up to the arrival of this one.
    pub(crate) fn step(
        &mut self,
        plan: &FanPlan,
        reading: Option<&ThermalSnapshot>,
        elapsed: Duration,
    ) -> Decision {
        self.since_good_reading = self.since_good_reading.saturating_add(elapsed);
        let Some(snapshot) = reading else {
            return self.missed_read(plan);
        };
        let mode = snapshot.power_mode.as_ref().map(|mode| mode.raw);
        if snapshot.g_mode == Some(true) || mode == Some(PowerMode::G_MODE_RAW) {
            return Decision::Leave(LoopExit::GModeOn);
        }
        if mode.is_some_and(|mode| mode != PowerMode::MANUAL_RAW) {
            return Decision::Leave(LoopExit::ModeChanged);
        }
        if !self.same_hardware(plan, snapshot) {
            return Decision::Leave(LoopExit::HardwareChanged);
        }

        if self.overdue() {
            return Decision::Leave(LoopExit::ReadFailed);
        }

        let temperatures = temperatures(snapshot);
        self.saw_manual_mode |= mode.is_some();
        // Without the mode, nothing shows that the reading can be trusted.
        let blind = mode.is_none();
        if blind || plan.sensors().any(|sensor| unread(&temperatures, sensor)) {
            if self.count_bad_read() {
                return Decision::Leave(LoopExit::ReadFailed);
            }
        } else {
            self.bad_reads = 0;
            self.since_good_reading = Duration::ZERO;
        }
        let targets = self.targets(plan, &temperatures, blind);
        let wanted = self.hold(targets);
        self.write_if_needed(snapshot, wanted)
    }

    /// Whether a reading has shown manual mode. Any other mode ends the loop,
    /// so this holds until it does.
    pub(crate) fn saw_manual_mode(&self) -> bool {
        self.saw_manual_mode
    }

    /// Takes the result of the write the last step asked for.
    pub(crate) fn record_write(&mut self, confirmed: bool) -> Option<LoopExit> {
        if confirmed {
            self.written.clone_from(&self.wanted);
            return None;
        }
        self.written = None;
        self.bad_writes = self.bad_writes.saturating_add(1);
        (self.bad_writes >= MAX_BAD_WRITES).then_some(LoopExit::WriteFailed)
    }

    /// With no earlier value to hold, the fans go to full at once: manual mode
    /// may have left them stopped. A write that was not confirmed is repeated.
    fn missed_read(&mut self, plan: &FanPlan) -> Decision {
        if self.overdue() || self.count_bad_read() {
            return Decision::Leave(LoopExit::ReadFailed);
        }
        if self.wanted.is_some() && self.wanted == self.written {
            return Decision::Keep;
        }
        let full = || vec![Percent::MAX; plan.fans().len()];
        let wanted = self.wanted.get_or_insert_with(full);
        write(wanted)
    }

    fn overdue(&self) -> bool {
        self.since_good_reading > self.max_reading_gap
    }

    /// Whether manual mode has to be left.
    fn count_bad_read(&mut self) -> bool {
        self.bad_reads = self.bad_reads.saturating_add(1);
        self.bad_reads >= MAX_BAD_READS
    }

    /// Names may repeat, so two sensors with one name swapping places cannot
    /// be noticed.
    fn same_hardware(&mut self, plan: &FanPlan, snapshot: &ThermalSnapshot) -> bool {
        if !plan.fits(snapshot.fans.len(), snapshot.temperatures.len()) {
            return false;
        }
        let names = snapshot.temperatures.iter().map(|sensor| &sensor.name);
        match &self.sensor_names {
            Some(known) => names.eq(known),
            None => {
                self.sensor_names = Some(names.cloned().collect());
                true
            }
        }
    }

    /// An unread sensor could be the hottest, so while one of a fan's sensors
    /// is missing, that fan does not go below its last value, or below full if
    /// it has none. A blind reading holds every fan so.
    fn targets(&self, plan: &FanPlan, temperatures: &[Option<f32>], blind: bool) -> Vec<u8> {
        let hot = temperatures
            .iter()
            .flatten()
            .any(|&degrees| degrees >= HARD_LIMIT_CELSIUS);
        plan.fans()
            .iter()
            .enumerate()
            .map(|(fan, curves)| {
                if hot {
                    return Percent::MAX;
                }
                let readable = curves.iter().filter_map(|entry| {
                    let degrees = temperatures.get(entry.sensor).copied().flatten()?;
                    // Rounded up, never to a cooler point of the curve.
                    Some((&entry.curve, degrees.ceil() as u8))
                });
                let from_curves = highest_boost(readable).unwrap_or(0);
                let hold = blind
                    || curves
                        .iter()
                        .any(|entry| unread(temperatures, entry.sensor));
                if !hold {
                    return from_curves;
                }
                let last = self.wanted.as_ref().and_then(|wanted| wanted.get(fan));
                from_curves.max(last.copied().unwrap_or(Percent::MAX))
            })
            .collect()
    }

    fn hold(&mut self, targets: Vec<u8>) -> Vec<u8> {
        self.recent.resize_with(targets.len(), VecDeque::new);
        self.recent
            .iter_mut()
            .zip(targets)
            .map(|(recent, target)| {
                recent.push_back(target);
                if recent.len() > HELD_STEPS {
                    recent.pop_front();
                }
                recent.iter().copied().max().unwrap_or(target)
            })
            .collect()
    }

    /// Writes when a value changes, or the machine no longer shows the last one.
    fn write_if_needed(&mut self, snapshot: &ThermalSnapshot, wanted: Vec<u8>) -> Decision {
        self.overrides = (self.overrides << 1) & ((1 << OVERRIDE_WINDOW) - 1);
        if let Some(written) = &self.written {
            let shown: Option<Vec<u32>> = snapshot.fans.iter().map(|fan| fan.boost).collect();
            if shown.is_some_and(|shown| boosts_match(written, &shown)) {
                self.bad_writes = 0;
            } else {
                self.written = None;
                self.overrides |= 1;
                if self.overrides.count_ones() >= MAX_OVERRIDES {
                    return Decision::Leave(LoopExit::WriteFailed);
                }
            }
        }
        let unchanged = self.written.as_ref() == Some(&wanted);
        self.wanted = Some(wanted.clone());
        if unchanged {
            return Decision::Keep;
        }
        write(&wanted)
    }
}

fn write(values: &[u8]) -> Decision {
    let boosts = values.iter().filter_map(|&v| Percent::new(v).ok());
    Decision::Write(boosts.collect())
}

fn unread(temperatures: &[Option<f32>], sensor: usize) -> bool {
    temperatures.get(sensor).copied().flatten().is_none()
}

/// A running machine is never at zero degrees or below, so such a value is a
/// failed read.
fn temperatures(snapshot: &ThermalSnapshot) -> Vec<Option<f32>> {
    snapshot
        .temperatures
        .iter()
        .map(|sensor| sensor.temperature.map(|t| t.get()).filter(|&t| t > 0.0))
        .collect()
}
